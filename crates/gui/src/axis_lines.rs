//! The axis editor's setup lines, without the window (DESIGN.md "The stack editor", point 4): what each
//! line shows, in %, and how a typed value goes back into the setup. Every change goes through core's own
//! constructors, so a value that couldn't work is refused and the setup stays as it was. Pure: tested anywhere.

use std::time::Duration;

use sidestick_core::axis::{
    AxisRange, AxisSetup, AxisSetupError, Curve, Deadzone, Limit, Smoothing,
};
use sidestick_core::preset_store::{PresetId, PresetLink};
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::stack_edit::{StackAt, StackEdit};

use crate::model::{Command, PresetLine};
use crate::preset_undo::Undo;

/// The curve's kind, as the editor offers it. Points are drawn and dragged on the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveChoice {
    Linear,
    Expo,
    Points,
}

impl CurveChoice {
    pub fn of(curve: &Curve) -> Self {
        match curve {
            Curve::Linear => Self::Linear,
            Curve::Expo(_) => Self::Expo,
            Curve::Points(_) => Self::Points,
        }
    }
}

/// How much expo a curve gets when picked from a straight one: soft around the center, noticeably.
pub const EXPO: f64 = 0.3;

/// The curve with this kind; one already of that kind is kept (its amount, its points).
pub fn choose_curve(setup: &mut AxisSetup, choice: CurveChoice) {
    if CurveChoice::of(&setup.curve) == choice {
        return;
    }
    setup.curve = match choice {
        CurveChoice::Linear => Curve::Linear,
        CurveChoice::Expo => Curve::Expo(EXPO),
        // Points taken from the curve as it was: nothing you can see changes, there's just handles to drag. A
        // straight line needs only its two ends (no middle points to remove first); a soft
        // center takes nine, a little closer toward the ends, where it's steepest: under 1 % off at any softness
        // (nothing jumps; five spaced evenly would be up to 8 % off at full softness).
        CurveChoice::Points => {
            let (lo, hi) = domain(setup);
            let n = if setup.curve == Curve::Linear { 1 } else { 8 };
            let pts: Vec<(f64, f64)> = (0..=n)
                .map(|i| {
                    let t = lo + (hi - lo) * f64::from(i) / f64::from(n);
                    let x = 0.5 * t + 0.5 * (t * std::f64::consts::FRAC_PI_2).sin();
                    (x, setup.curve.apply(x))
                })
                .collect();
            Curve::points(&pts).unwrap_or_default()
        }
    };
}

/// The curve's own input, after the deadzones: -1 ..= 1 on a centered axis, 0 ..= 1 (rest to full) on a
/// one-sided one. Its output covers the same range.
pub fn domain(setup: &AxisSetup) -> (f64, f64) {
    match setup.range {
        AxisRange::Centered => (-1.0, 1.0),
        AxisRange::OneSided => (0.0, 1.0),
    }
}

/// The handles the graph shows: a curve's points, else its two ends (a straight or soft curve), so an end can be
/// grabbed at once ("output 12 % at 0 %" with no double-click nor points to delete first).
pub fn handles(setup: &AxisSetup) -> Vec<(f64, f64)> {
    points(setup).unwrap_or_else(|| {
        let (lo, hi) = domain(setup);
        vec![(lo, setup.curve.apply(lo)), (hi, setup.curve.apply(hi))]
    })
}

/// Grabbing handle `i` of [`handles`]: a straight or soft curve becomes one through points first (looking the
/// same); the index of that handle among the points.
pub fn grab_handle(setup: &mut AxisSetup, i: usize) -> usize {
    if points(setup).is_some() {
        return i;
    }
    choose_curve(setup, CurveChoice::Points);
    if i == 0 {
        0
    } else {
        points(setup).map_or(0, |p| p.len() - 1)
    }
}

/// The curve's points, when it goes through points.
pub fn points(setup: &AxisSetup) -> Option<Vec<(f64, f64)>> {
    match &setup.curve {
        Curve::Points(s) => Some(s.points().collect()),
        _ => None,
    }
}

/// Where a curve point shows on the graph (the device's whole stroke → what the game gets): its input put back
/// through the deadzones, its output through invert and the limit. So the handles sit on the drawn line.
pub fn to_graph(setup: &AxisSetup, (x, y): (f64, f64)) -> (f64, f64) {
    let d = &setup.deadzone;
    let (lim_lo, lim_hi) = (setup.limit.low(), setup.limit.high());
    match setup.range {
        AxisRange::Centered => {
            let (cl, ch) = d.center_band();
            let gx = if x > 0.0 {
                ch + x * (1.0 - d.high_end() - ch)
            } else if x < 0.0 {
                cl + x * (cl + 1.0 - d.low_end())
            } else {
                (cl + ch) / 2.0
            };
            let v = if setup.invert { -y } else { y };
            (gx, if v < 0.0 { v * lim_lo } else { v * lim_hi })
        }
        AxisRange::OneSided => {
            let t = d.low_end() + x * (1.0 - d.low_end() - d.high_end());
            let c = y.clamp(0.0, 1.0);
            let c = if setup.invert { 1.0 - c } else { c };
            (2.0 * t - 1.0, 2.0 * c * lim_hi - 1.0)
        }
    }
}

/// The other way: a spot on the graph as a curve point (clamped to the curve's range).
pub fn from_graph(setup: &AxisSetup, (gx, gy): (f64, f64)) -> (f64, f64) {
    let d = &setup.deadzone;
    let (lim_lo, lim_hi) = (setup.limit.low(), setup.limit.high());
    match setup.range {
        AxisRange::Centered => {
            let (cl, ch) = d.center_band();
            let x = if gx > ch {
                (gx - ch) / (1.0 - d.high_end() - ch)
            } else if gx < cl {
                (gx - cl) / (cl + 1.0 - d.low_end())
            } else {
                0.0
            };
            let v = if gy < 0.0 { gy / lim_lo } else { gy / lim_hi };
            let y = if setup.invert { -v } else { v };
            (x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0))
        }
        AxisRange::OneSided => {
            let t = (gx + 1.0) / 2.0;
            let x = (t - d.low_end()) / (1.0 - d.low_end() - d.high_end());
            let c = ((gy + 1.0) / 2.0 / lim_hi).clamp(0.0, 1.0);
            let y = if setup.invert { 1.0 - c } else { c };
            (x.clamp(0.0, 1.0), y)
        }
    }
}

/// The least room between two points, in the curve's input (a point can't pass its neighbor).
pub const GAP: f64 = 0.02;

/// Moves the `i`-th point. The two ends keep their place on the input (the curve always spans the whole
/// stroke), only their output moves; a middle point stays between its neighbors.
pub fn move_point(setup: &mut AxisSetup, i: usize, (x, y): (f64, f64)) {
    let Some(mut pts) = points(setup) else {
        return;
    };
    if i >= pts.len() {
        return;
    }
    let (lo, hi) = domain(setup);
    let x = if i == 0 || i == pts.len() - 1 {
        pts[i].0
    } else {
        x.clamp(pts[i - 1].0 + GAP, pts[i + 1].0 - GAP)
    };
    pts[i] = (x, y.clamp(lo, hi));
    if let Some(c) = rebuilt(setup, &pts) {
        setup.curve = c;
    }
}

/// A new point at `x` (curve input), on the curve as it is: nothing changes until it's dragged. None when
/// there's no room (at an end, or too close to a point).
pub fn add_point(setup: &mut AxisSetup, x: f64) -> Option<usize> {
    let mut pts = points(setup)?;
    let (lo, hi) = domain(setup);
    if x <= lo + GAP || x >= hi - GAP || pts.iter().any(|p| (p.0 - x).abs() < GAP) {
        return None;
    }
    let i = pts.partition_point(|p| p.0 < x);
    pts.insert(i, (x, setup.curve.apply(x)));
    setup.curve = rebuilt(setup, &pts)?;
    Some(i)
}

/// The curve through new points, as round as it was (its softness kept).
fn rebuilt(setup: &AxisSetup, pts: &[(f64, f64)]) -> Option<Curve> {
    let softness = softness_pct(setup).map_or(1.0, |p| p / 100.0);
    let spline = sidestick_core::axis::Spline::new(pts).ok()?;
    let spline = spline.with_softness(softness).ok()?;
    Some(Curve::Points(spline.with_center_lock(center_locked(setup))))
}

/// The curve's center lock (saved with it, so Ctrl+Z covers it). On unless a curve
/// through points says otherwise.
pub fn center_locked(setup: &AxisSetup) -> bool {
    match &setup.curve {
        Curve::Points(s) => s.center_locked(),
        _ => true,
    }
}

pub fn set_center_lock(setup: &mut AxisSetup, locked: bool) {
    if let Curve::Points(s) = &setup.curve {
        setup.curve = Curve::Points(s.clone().with_center_lock(locked));
    }
}

/// How round a curve through points is between them, in % (100 = the smooth curve), when it goes through points.
pub fn softness_pct(setup: &AxisSetup) -> Option<f64> {
    match &setup.curve {
        Curve::Points(s) => Some(s.softness() * 100.0),
        _ => None,
    }
}

pub fn set_softness(setup: &mut AxisSetup, pct: f64) {
    if let Curve::Points(s) = &setup.curve
        && let Ok(s) = s.clone().with_softness((pct / 100.0).clamp(0.0, 1.0))
    {
        setup.curve = Curve::Points(s);
    }
}

/// Whether the `i`-th point sits on the center line (output 0): with the center lock on, it
/// only slides along it.
pub fn on_center_line(setup: &AxisSetup, i: usize) -> bool {
    center_point(setup) == Some(i)
}

/// The curve's center point: on a centered curve through points, the first point on the center line (output 0).
/// Only one: it's drawn in its own color, and the center lock is about it.
pub fn center_point(setup: &AxisSetup) -> Option<usize> {
    if setup.range != AxisRange::Centered {
        return None;
    }
    points(setup)?.iter().position(|p| p.1.abs() < 1e-9)
}

/// A point added near the center line, when the curve has no center point yet, becomes it: put on the line.
/// `near`: whether the click was close to the line.
pub fn add_point_near_center(setup: &mut AxisSetup, x: f64, near: bool) -> Option<usize> {
    let had_center = center_point(setup).is_some();
    let i = add_point(setup, x)?;
    if near && !had_center && setup.range == AxisRange::Centered {
        move_point(setup, i, (x, 0.0));
    }
    Some(i)
}

/// Removes a middle point; the ends stay (a curve spans the whole stroke).
pub fn remove_point(setup: &mut AxisSetup, i: usize) {
    let Some(mut pts) = points(setup) else {
        return;
    };
    if i == 0 || i + 1 >= pts.len() {
        return;
    }
    pts.remove(i);
    if let Some(c) = rebuilt(setup, &pts) {
        setup.curve = c;
    }
}

/// The expo amount in %, when the curve is an expo.
pub fn expo_pct(setup: &AxisSetup) -> Option<f64> {
    match setup.curve {
        Curve::Expo(k) => Some(k * 100.0),
        _ => None,
    }
}

pub fn set_expo(setup: &mut AxisSetup, pct: f64) -> Result<(), AxisSetupError> {
    setup.curve = Curve::expo(pct / 100.0)?;
    Ok(())
}

/// The deadzones in %: (low end, center, high end). The center is None for a band off the middle (only a
/// profile file sets one; the editor shows it but leaves it as it is).
pub fn deadzones_pct(setup: &AxisSetup) -> (f64, Option<f64>, f64) {
    let d = &setup.deadzone;
    (
        d.low_end() * 100.0,
        d.center().map(|c| c * 100.0),
        d.high_end() * 100.0,
    )
}

/// New deadzones in %. `center` None keeps the band as it is (off the middle).
pub fn set_deadzones(
    setup: &mut AxisSetup,
    low_end: f64,
    center: Option<f64>,
    high_end: f64,
) -> Result<(), AxisSetupError> {
    let (lo, hi) = (low_end / 100.0, high_end / 100.0);
    setup.deadzone = match center {
        Some(c) => Deadzone::new(lo, c / 100.0, hi)?,
        None => Deadzone::with_band(lo, setup.deadzone.center_band(), hi)?,
    };
    Ok(())
}

/// The output limit in %: one value when both sides are the same (the usual), else (low, high).
pub fn limit_pct(setup: &AxisSetup) -> (f64, f64) {
    (setup.limit.low() * 100.0, setup.limit.high() * 100.0)
}

pub fn set_limit(setup: &mut AxisSetup, low: f64, high: f64) -> Result<(), AxisSetupError> {
    setup.limit = Limit::new(low / 100.0, high / 100.0)?;
    Ok(())
}

/// Smoothing's own length, None at the default; None at all: off.
pub fn smoothing(setup: &AxisSetup) -> Option<Option<Duration>> {
    match setup.smoothing {
        Smoothing::Off => None,
        Smoothing::Default => Some(None),
        Smoothing::Own(d) => Some(Some(d)),
    }
}

/// Smoothing on (at the default, or as it was) or off.
pub fn set_smoothing_on(setup: &mut AxisSetup, on: bool) {
    setup.smoothing = match (on, setup.smoothing) {
        (true, Smoothing::Off) => Smoothing::Default,
        (true, was) => was,
        (false, _) => Smoothing::Off,
    };
}

/// Its length: its own, or None at the default.
pub fn set_smoothing(setup: &mut AxisSetup, own: Option<Duration>) {
    setup.smoothing = own.map_or(Smoothing::Default, Smoothing::Own);
}

/// The curve as drawn on the graph: `n` + 1 points (input, output), both on -1 ..= 1, the full stroke of the
/// device and of the vJoy axis, every step applied (what the game gets).
/// The live dot (DESIGN.md "GUI", point 4): where the stick (`raw`, device space) sits on the graph,
/// and "in … → out …" in whole % as shown (0 … 100 one-sided, -100 … 100 centered). Smoothing aside: it's what the
/// curve gives, as the graph draws it.
pub fn live_point(setup: &AxisSetup, raw: f64) -> ((f64, f64), (f64, f64)) {
    let raw = raw.clamp(-1.0, 1.0);
    let out = setup.apply(raw);
    let shown = |v: f64| {
        match setup.range {
            AxisRange::Centered => v * 100.0,
            AxisRange::OneSided => (v + 1.0) / 2.0 * 100.0,
        }
        .round()
    };
    ((raw, out), (shown(raw), shown(out)))
}

pub fn samples(setup: &AxisSetup, n: usize) -> Vec<(f64, f64)> {
    (0..=n)
        .map(|i| {
            let x = -1.0 + 2.0 * i as f64 / n as f64;
            (x, setup.apply(x))
        })
        .collect()
}

/// The deadzone bands on the graph's input axis, on -1 ..= 1: the ends, and the center's on a centered axis.
pub fn dead_bands(setup: &AxisSetup) -> Vec<(f64, f64)> {
    let d = &setup.deadzone;
    let mut bands = Vec::new();
    match setup.range {
        AxisRange::Centered => {
            bands.push((-1.0, -1.0 + d.low_end()));
            bands.push(d.center_band());
            bands.push((1.0 - d.high_end(), 1.0));
        }
        // One-sided: the ends are fractions of the whole stroke.
        AxisRange::OneSided => {
            bands.push((-1.0, -1.0 + 2.0 * d.low_end()));
            bands.push((1.0 - 2.0 * d.high_end(), 1.0));
        }
    }
    bands.retain(|(a, b)| b > a);
    bands
}

/// The axis linked to a preset ("Load preset"): it uses the preset's setup, as a whole (DESIGN.md "Axis
/// presets"); sent as the editor's usual edit.
pub fn load_preset(action: &mut Action, preset: &PresetLine) {
    if let ActionKind::Axis { setup, .. } = &mut action.kind {
        *setup = preset.setup.clone();
        action.preset = Some(PresetLink {
            id: Some(preset.id),
            name: preset.name.clone(),
        });
    }
}

/// "Copy to edit here": the axis keeps the preset's setup as its own copy, the preset unchanged.
pub fn make_own(action: &mut Action) {
    action.preset = None;
}

/// "Save as preset": what the editor sends, in order. The setup as it is now first, if not sent yet (the new
/// preset is made from the profile's axis); then the preset. The editor's copy is linked at once, so it
/// sends nothing more of its own.
pub fn save_as(
    action: &mut Action,
    sent: &mut Action,
    at: StackAt,
    index: usize,
    name: &str,
) -> Vec<Command> {
    let ActionKind::Axis { setup, .. } = &action.kind else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if action != sent {
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::Replace(index, Box::new(action.clone())),
        });
    }
    let id = sidestick_core::preset_store::new_id();
    out.push(Command::SavePreset {
        id,
        name: name.trim().to_string(),
        setup: setup.clone(),
    });
    action.preset = Some(PresetLink {
        id: Some(id),
        name: name.trim().to_string(),
    });
    *sent = action.clone();
    out
}

/// The preset a link points at: by its ID, or by name for a link that never found its preset (a missing one).
pub fn line_of<'a>(presets: &'a [PresetLine], link: &PresetLink) -> Option<&'a PresetLine> {
    presets.iter().find(|p| match link.id {
        Some(id) => p.id == id,
        None => sidestick_core::same_name(&p.name, &link.name),
    })
}

/// Whether a name is free for a new preset (case doesn't matter, as in the presets folder).
pub fn name_free(presets: &[PresetLine], name: &str) -> bool {
    sidestick_core::name_free(name, presets.iter().map(|p| p.name.as_str()))
}

/// Whether `new` can be the new name of the preset `id`: not empty, no other preset's (its own in other letters is
/// fine).
pub fn rename_free(presets: &[PresetLine], id: PresetId, new: &str) -> bool {
    let others = (presets.iter())
        .filter(|p| p.id != id)
        .map(|p| p.name.as_str());
    sidestick_core::name_free(new, others)
}

/// A preset edited for every axis using it ("Edit for all N axes", step J3b), with the window's own undo
/// ([`crate::preset_undo`]): its changes are undone here until the window closes.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetEdit {
    pub id: PresetId,
    pub name: String,
    undo: Undo<AxisSetup>,
}

impl PresetEdit {
    pub fn start(id: PresetId, name: &str, setup: &AxisSetup) -> Self {
        Self {
            id,
            name: name.to_string(),
            undo: Undo::start(setup.clone()),
        }
    }

    /// Cancel: back to the setup its editing began with, sent if anything changed since.
    pub fn back_to_start(&mut self) -> Option<Command> {
        let setup = self.undo.back_to_start()?;
        Some(self.command(setup))
    }

    /// The setup as it is now, once the mouse is up: a change goes out, its step back what the preset's file holds
    /// (`file`, from the view).
    pub fn changed(&mut self, setup: &AxisSetup, file: Option<&AxisSetup>) -> Option<Command> {
        let setup = self.undo.changed(setup, file)?;
        Some(self.command(setup))
    }

    /// Ctrl+Z: the setup one step back (into `setup`), sent.
    pub fn undo(&mut self, setup: &mut AxisSetup) -> Option<Command> {
        let setup = self.undo.undo(setup)?;
        Some(self.command(setup))
    }

    /// Ctrl+Y: one step forward again.
    pub fn redo(&mut self, setup: &mut AxisSetup) -> Option<Command> {
        let setup = self.undo.redo(setup)?;
        Some(self.command(setup))
    }

    fn command(&self, setup: AxisSetup) -> Command {
        Command::EditPreset { id: self.id, setup }
    }
}

/// A plain mapping's Range is its calibration's (`followed`, None: nothing to follow): put on it, true. One with a curve, a
/// deadzone or a limit keeps the Range they were drawn on, the user's to change.
pub fn follow_range(setup: &mut AxisSetup, followed: Option<AxisRange>) -> bool {
    let Some(range) = followed.filter(|_| setup.is_plain()) else {
        return false;
    };
    setup.range = range;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::{Axis, Control, DeviceId, InputRef};
    use sidestick_core::output::{VJoyAxis, VJoyId};

    #[test]
    fn the_range_follows_the_calibration_until_something_is_drawn_on_it() {
        let mut s = AxisSetup::default();
        assert!(!follow_range(&mut s, None), "not calibrated: the user's");
        assert!(follow_range(&mut s, Some(AxisRange::OneSided)));
        assert_eq!(s.range, AxisRange::OneSided);
        s.curve = Curve::expo(0.3).unwrap();
        assert!(!follow_range(&mut s, Some(AxisRange::Centered)));
        assert_eq!(s.range, AxisRange::OneSided, "the curve's");
        s.curve = Curve::Linear;
        assert!(follow_range(&mut s, Some(AxisRange::Centered)));
        assert_eq!(s.range, AxisRange::Centered);
    }

    #[test]
    fn the_live_dot_reads_in_and_out_as_shown() {
        let straight = AxisSetup::default();
        assert_eq!(live_point(&straight, 0.24), ((0.24, 0.24), (24.0, 24.0)));
        let one_sided = AxisSetup {
            range: AxisRange::OneSided,
            ..AxisSetup::default()
        };
        assert_eq!(live_point(&one_sided, 0.0).1, (50.0, 50.0), "half way");
        assert_eq!(live_point(&one_sided, -1.0).1, (0.0, 0.0), "at rest");
        let soft = AxisSetup {
            curve: Curve::expo(0.5).unwrap(),
            ..AxisSetup::default()
        };
        let ((x, y), (i, o)) = live_point(&soft, 0.5);
        assert_eq!((x, i), (0.5, 50.0));
        assert!(y < 0.5 && o < 50.0, "a soft center gives less: {o}");
        assert_eq!(live_point(&straight, 1.3).1, (100.0, 100.0), "clamped");
    }

    fn axis_action() -> Action {
        Action {
            enabled: true,
            kind: ActionKind::Axis {
                setup: AxisSetup::default(),
                target: VJoyAxis {
                    device: VJoyId(1),
                    axis: Axis::X,
                }
                .into(),
            },
            when: Default::default(),
            press: Default::default(),
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        }
    }

    fn at() -> StackAt {
        StackAt {
            mode: Default::default(),
            input: InputRef {
                device: DeviceId::ZONES,
                control: Control::Axis(Axis::X),
            },
            block: 0,
        }
    }

    #[test]
    fn a_failed_write_leaves_no_step_the_file_never_had() {
        let file = AxisSetup::default();
        let mut s = file.clone();
        let mut e = PresetEdit::start(PresetId::from_u128(4), "Soft", &s);
        // Inverted, sent, but the write fails: the file stays as it was.
        s.invert = true;
        assert!(e.changed(&s, Some(&file)).is_some());
        // Then a limit: the step back is the file's setup, not the inverted one that never got written.
        set_limit(&mut s, 80.0, 80.0).unwrap();
        assert!(e.changed(&s, Some(&file)).is_some());
        let Some(Command::EditPreset { setup, .. }) = e.undo(&mut s) else {
            panic!()
        };
        assert_eq!(setup, file);
        assert_eq!(e.undo(&mut s), None);
    }

    #[test]
    fn a_preset_is_undone_in_the_window_and_redone() {
        let mut s = AxisSetup::default();
        let mut e = PresetEdit::start(PresetId::from_u128(4), "Soft", &s);
        assert_eq!(e.changed(&s, None), None);
        s.invert = true;
        let sent = |c: Option<Command>| match c {
            Some(Command::EditPreset { id, setup }) => {
                assert_eq!(id, PresetId::from_u128(4));
                setup
            }
            other => panic!("{other:?}"),
        };
        assert!(sent(e.changed(&s, None)).invert);
        set_limit(&mut s, 80.0, 80.0).unwrap();
        sent(e.changed(&s, None));
        // Back twice, to the start; nothing further.
        assert!(sent(e.undo(&mut s)).invert);
        assert!(!sent(e.undo(&mut s)).invert);
        assert_eq!(s, AxisSetup::default());
        assert_eq!(e.undo(&mut s), None);
        // Forward again, then a new change drops what was ahead.
        assert!(sent(e.redo(&mut s)).invert);
        s.invert = false;
        sent(e.changed(&s, None));
        assert_eq!(e.redo(&mut s), None);
        // Cancel: back to where it began; nothing to send when nothing changed.
        set_limit(&mut s, 70.0, 70.0).unwrap();
        sent(e.changed(&s, None));
        assert_eq!(sent(e.back_to_start()), AxisSetup::default());
        assert_eq!(e.back_to_start(), None);
    }

    #[test]
    fn a_preset_is_loaded_whole_and_copied_back() {
        let soft = PresetLine {
            id: PresetId::from_u128(1),
            name: "Soft pitch".into(),
            setup: AxisSetup {
                invert: true,
                ..AxisSetup::default()
            },
            used_by: 3,
            profiles: 1,
            uses: Vec::new(),
        };
        let mut a = axis_action();
        load_preset(&mut a, &soft);
        assert_eq!(
            a.preset.as_ref().map(|l| (l.id, l.name.as_str())),
            Some((Some(soft.id), "Soft pitch"))
        );
        assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if setup.invert));
        make_own(&mut a);
        assert_eq!(a.preset, None);
        assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if setup.invert));
        assert!(!name_free(std::slice::from_ref(&soft), " soft PITCH "));
        assert!(name_free(std::slice::from_ref(&soft), "Hard pitch"));
        assert!(!name_free(&[], "  "));
        // A rename: its own name in other letters is fine, another preset's isn't.
        let hard = PresetLine {
            id: PresetId::from_u128(2),
            name: "Hard".into(),
            ..soft.clone()
        };
        let both = [soft, hard];
        assert!(rename_free(&both, PresetId::from_u128(1), "SOFT pitch"));
        assert!(rename_free(&both, PresetId::from_u128(1), "Precision"));
        assert!(!rename_free(&both, PresetId::from_u128(1), "hard"));
        assert!(!rename_free(&both, PresetId::from_u128(1), " "));
    }

    #[test]
    fn saving_sends_the_setup_first_then_links_without_more() {
        let mut a = axis_action();
        let mut sent = a.clone();
        // A change not sent yet (the mouse still down a moment ago): it goes first.
        if let ActionKind::Axis { setup, .. } = &mut a.kind {
            setup.invert = true;
        }
        let out = save_as(&mut a, &mut sent, at(), 2, " Soft ");
        assert_eq!(out.len(), 2);
        match &out[0] {
            Command::StackEdit {
                edit: StackEdit::Replace(2, sent_action),
                ..
            } => assert_eq!(sent_action.preset, None),
            other => panic!("{other:?}"),
        }
        assert!(
            matches!(&out[1], Command::SavePreset { id, name, setup } if name == "Soft" && setup.invert
                && a.preset.as_ref().is_some_and(|l| l.id == Some(*id) && l.name == "Soft"))
        );
        assert_eq!(a, sent);
        // Nothing pending: only the preset.
        let out = save_as(&mut a.clone(), &mut a.clone(), at(), 2, "Other");
        assert_eq!(out.len(), 1);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn a_refused_value_leaves_the_setup_as_it_was() {
        let mut s = AxisSetup::default();
        set_deadzones(&mut s, 2.0, Some(4.0), 3.0).unwrap();
        let before = s.clone();
        // Nothing of the stroke left: refused.
        assert!(set_deadzones(&mut s, 60.0, Some(4.0), 50.0).is_err());
        assert!(set_limit(&mut s, 0.0, 100.0).is_err());
        assert!(set_expo(&mut s, 120.0).is_err());
        assert_eq!(s, before);
        let (lo, c, hi) = deadzones_pct(&s);
        assert!(close(lo, 2.0) && close(c.unwrap(), 4.0) && close(hi, 3.0));
    }

    #[test]
    fn an_off_center_band_is_kept_when_the_ends_change() {
        let mut s = AxisSetup {
            deadzone: Deadzone::with_band(0.0, (0.02, 0.08), 0.0).unwrap(),
            ..AxisSetup::default()
        };
        assert_eq!(deadzones_pct(&s).1, None);
        set_deadzones(&mut s, 5.0, None, 5.0).unwrap();
        assert_eq!(s.deadzone.center_band(), (0.02, 0.08));
        assert!(close(s.deadzone.low_end(), 0.05));
    }

    #[test]
    fn picking_a_curve_keeps_one_of_the_same_kind() {
        let mut s = AxisSetup::default();
        choose_curve(&mut s, CurveChoice::Expo);
        assert_eq!(s.curve, Curve::Expo(EXPO));
        set_expo(&mut s, 55.0).unwrap();
        choose_curve(&mut s, CurveChoice::Expo);
        assert!(close(expo_pct(&s).unwrap(), 55.0));
        choose_curve(&mut s, CurveChoice::Linear);
        assert_eq!(s.curve, Curve::Linear);
        assert_eq!(expo_pct(&s), None);
    }

    #[test]
    fn smoothing_on_starts_at_the_default_and_keeps_a_set_one() {
        let mut s = AxisSetup::default();
        assert_eq!(smoothing(&s), None);
        set_smoothing_on(&mut s, true);
        assert_eq!(smoothing(&s), Some(None));
        let own = Some(Duration::from_millis(150));
        set_smoothing(&mut s, own);
        set_smoothing_on(&mut s, true);
        assert_eq!(smoothing(&s), Some(own), "the default's number, theirs");
        set_smoothing_on(&mut s, false);
        assert_eq!(s.smoothing, Smoothing::Off);
    }

    fn tuned(range: AxisRange) -> AxisSetup {
        let mut s = AxisSetup {
            range,
            invert: true,
            ..AxisSetup::default()
        };
        set_deadzones(&mut s, 3.0, Some(6.0), 2.0).unwrap();
        set_limit(&mut s, 80.0, 80.0).unwrap();
        choose_curve(&mut s, CurveChoice::Expo);
        choose_curve(&mut s, CurveChoice::Points);
        s
    }

    #[test]
    fn handles_sit_on_the_drawn_curve_and_come_back() {
        for range in [AxisRange::Centered, AxisRange::OneSided] {
            let s = tuned(range);
            let pts = points(&s).unwrap();
            assert_eq!(pts.len(), 9);
            for p in pts {
                let (gx, gy) = to_graph(&s, p);
                // On the line the game gets (away from the center band, where the input reads 0)…
                if p.0 != 0.0 {
                    assert!((s.apply(gx) - gy).abs() < 1e-6, "{range:?} {p:?}");
                }
                // …and back to the same point.
                let back = from_graph(&s, (gx, gy));
                assert!(
                    close(back.0, p.0) && (back.1 - p.1).abs() < 1e-9,
                    "{range:?} {p:?}"
                );
            }
        }
    }

    #[test]
    fn picking_points_keeps_the_curve_as_it_was() {
        let mut s = AxisSetup::default();
        choose_curve(&mut s, CurveChoice::Expo);
        let before: Vec<_> = samples(&s, 8).into_iter().map(|p| p.1).collect();
        choose_curve(&mut s, CurveChoice::Points);
        for (i, p) in samples(&s, 8).into_iter().enumerate() {
            // Through the same points, the spline is close to the expo between them.
            assert!(
                (p.1 - before[i]).abs() < 0.03,
                "{i}: {} vs {}",
                p.1,
                before[i]
            );
        }
    }

    /// "Edit points" starts from the curve as it is, whatever its softness (nothing jumps).
    #[test]
    fn edit_points_keeps_a_soft_center_at_any_softness() {
        let mut worst = (0.0_f64, String::new());
        for range in [AxisRange::Centered, AxisRange::OneSided] {
            for k in [0.0, 25.0, 50.0, 75.0, 100.0] {
                let mut s = AxisSetup {
                    range,
                    ..AxisSetup::default()
                };
                choose_curve(&mut s, CurveChoice::Expo);
                set_expo(&mut s, k).unwrap();
                let before: Vec<_> = samples(&s, 40).into_iter().map(|p| p.1).collect();
                choose_curve(&mut s, CurveChoice::Points);
                for (i, p) in samples(&s, 40).into_iter().enumerate() {
                    let gap = (p.1 - before[i]).abs();
                    if gap > worst.0 {
                        worst = (gap, format!("{range:?} softness {k}, sample {i}"));
                    }
                }
            }
        }
        // Under 1 % of the travel: the eye can't tell, the hand neither.
        assert!(worst.0 < 0.01, "off by {} at {}", worst.0, worst.1);
    }

    #[test]
    fn a_straight_line_becomes_its_two_ends_and_a_soft_center_nine_points() {
        let mut s = AxisSetup::default();
        choose_curve(&mut s, CurveChoice::Points);
        assert_eq!(points(&s).unwrap(), vec![(-1.0, -1.0), (1.0, 1.0)]);
        let mut s = AxisSetup::default();
        choose_curve(&mut s, CurveChoice::Expo);
        choose_curve(&mut s, CurveChoice::Points);
        assert_eq!(points(&s).unwrap().len(), 9);
    }

    #[test]
    fn an_end_of_a_straight_curve_is_grabbed_at_once() {
        // A one-sided throttle: its rest end raised to 12 %.
        let mut s = AxisSetup {
            range: AxisRange::OneSided,
            ..AxisSetup::default()
        };
        assert_eq!(handles(&s), vec![(0.0, 0.0), (1.0, 1.0)]);
        let i = grab_handle(&mut s, 0);
        move_point(&mut s, i, (0.3, 0.12));
        assert_eq!(points(&s).unwrap(), vec![(0.0, 0.12), (1.0, 1.0)]);
        assert!(close(s.apply_travel(0.0), 2.0 * 0.12 - 1.0));
        // A soft center's far end: the last of its nine points.
        let mut s = AxisSetup::default();
        choose_curve(&mut s, CurveChoice::Expo);
        assert_eq!(handles(&s).len(), 2);
        assert_eq!(grab_handle(&mut s, 1), 8);
        // Already points: the same index.
        assert_eq!(grab_handle(&mut s, 2), 2);
    }

    fn straight_points() -> AxisSetup {
        AxisSetup {
            curve: Curve::points(&[(-1.0, -1.0), (1.0, 1.0)]).unwrap(),
            ..AxisSetup::default()
        }
    }

    #[test]
    fn a_point_added_near_the_line_becomes_the_only_center_point() {
        let mut s = straight_points();
        assert_eq!(center_point(&s), None);
        // Near the line, no center yet: on the line, the center point.
        let i = add_point_near_center(&mut s, 0.2, true).unwrap();
        assert_eq!(center_point(&s), Some(i));
        assert!(close(points(&s).unwrap()[i].1, 0.0));
        // A second one near the line stays where the curve is: only one center point.
        let j = add_point_near_center(&mut s, 0.6, true).unwrap();
        assert!(points(&s).unwrap()[j].1 > 0.0);
        assert_eq!(center_point(&s), Some(i));
        // Far from the line: a plain point.
        let mut t = straight_points();
        add_point_near_center(&mut t, 0.2, false);
        assert_eq!(center_point(&t), None);
    }

    #[test]
    fn softness_survives_moving_adding_and_removing_points() {
        let mut s = tuned(AxisRange::Centered);
        set_softness(&mut s, 40.0);
        move_point(&mut s, 1, (-0.6, -0.3));
        let i = add_point(&mut s, 0.2).unwrap();
        remove_point(&mut s, i);
        assert!(close(softness_pct(&s).unwrap(), 40.0));
        set_softness(&mut s, 250.0);
        assert!(close(softness_pct(&s).unwrap(), 100.0));
        // The middle point of a centered curve is on the center line; a one-sided axis has none.
        assert!(on_center_line(&s, 4) && !on_center_line(&s, 1));
        assert!(!on_center_line(&tuned(AxisRange::OneSided), 0));
    }

    #[test]
    fn points_stay_in_order_and_the_ends_stay_put() {
        let mut s = tuned(AxisRange::Centered);
        // A middle point can't pass its neighbor.
        move_point(&mut s, 1, (0.9, 0.2));
        let pts = points(&s).unwrap();
        assert!(close(pts[1].0, pts[2].0 - GAP) && close(pts[1].1, 0.2));
        // An end keeps its input, only its output moves.
        move_point(&mut s, 8, (0.3, 0.7));
        let pts = points(&s).unwrap();
        assert!(close(pts[8].0, 1.0) && close(pts[8].1, 0.7));
        // Added on the curve as it is, then removed; the ends can't be.
        let at = s.curve.apply(0.25);
        let i = add_point(&mut s, 0.25).unwrap();
        assert!(close(points(&s).unwrap()[i].1, at));
        assert_eq!(add_point(&mut s, 0.255), None);
        assert_eq!(add_point(&mut s, 1.0), None);
        remove_point(&mut s, i);
        remove_point(&mut s, 0);
        assert_eq!(points(&s).unwrap().len(), 9);
    }

    #[test]
    fn the_graph_shows_every_step_and_the_bands() {
        let mut s = AxisSetup::default();
        set_deadzones(&mut s, 0.0, Some(10.0), 0.0).unwrap();
        s.invert = true;
        let pts = samples(&s, 20);
        assert_eq!(pts.len(), 21);
        assert!(close(pts[0].1, 1.0) && close(pts[20].1, -1.0));
        assert!(close(pts[10].1, 0.0));
        assert_eq!(dead_bands(&s), vec![(-0.1, 0.1)]);
        s.range = AxisRange::OneSided;
        set_deadzones(&mut s, 5.0, Some(10.0), 0.0).unwrap();
        assert_eq!(dead_bands(&s), vec![(-1.0, -0.9)]);
    }
}
