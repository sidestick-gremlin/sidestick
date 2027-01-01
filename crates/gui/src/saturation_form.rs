//! A saturation's window, without egui (tested anywhere): what moves it, its maximum, its presets and what its graph shows
//! (DESIGN.md "Saturation"; sketch `docs/gui/saturation.html`).

use std::time::Duration;

use sidestick_core::axis::{AxisRange, AxisSetup};
use sidestick_core::eval::{Stepped, SteppedRead};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::modifier::{self, Modifier};
use sidestick_core::preset_store::{PresetId, PresetLink, new_id};
use sidestick_core::profile::{Action, ActionKind, merge_of};
use sidestick_core::saturation::{self, MAX, Rest};
use sidestick_core::stack_edit::{StackAt, StackEdit};
use sidestick_core::stepped::{stepped_input, stepped_of};
use sidestick_core::travel::Travel;
use sidestick_core::trim;

use crate::i18n::Words;
use crate::model::{Command, DeviceView, LiveInputs, SaturationPresetLine, TrimLine};
use crate::preset_undo::Undo;

/// What the window remembers between frames, a saturation's or a trim's (its presets left aside).
#[derive(Debug, Clone, Default)]
pub struct SaturationState {
    /// The field is blue: Ctrl + move or turn fills it.
    pub recording: bool,
    /// Why the last input didn't fill it.
    pub refused: Option<Refused>,
    /// The maximum as typed: anything until it reads as one. None: as it is.
    pub typed: Option<String>,
    /// The new preset's name while it's typed.
    pub naming: Option<String>,
    /// The preset's new name while it's typed (editing it, "Rename" clicked).
    pub renaming: Option<String>,
    /// A name field to select as it shows.
    pub select_name: bool,
    /// The preset whose ✕ was clicked, waiting for its confirmation.
    pub deleting: Option<PresetId>,
    /// The linked preset edited for every axis, with its undo (dropped with the window).
    pub editing: Option<PresetEdit>,
    /// While Off, a stepped axis moved here as the engine would, from the middle: the graph bends with the knob.
    trial: Stepped,
    /// Which axis that is.
    trial_of: Option<InputRef>,
    /// What its key says, for its picture.
    pub amount: Amount,
}

/// Why an input didn't fill the blue field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// The axis itself, or one its merge reads.
    Itself,
    /// A knob or a button that isn't an axis yet: "Make it an axis with another button…" makes one.
    NotAnAxis,
    /// It trims another axis: the place of that one in [`DeviceView::trims`] (EDGE_CASES T17).
    Trims(usize),
}

/// A preset being edited for every axis using it.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetEdit {
    pub id: PresetId,
    undo: Undo<u8>,
}

impl PresetEdit {
    pub fn start(id: PresetId, max: u8) -> Self {
        Self {
            id,
            undo: Undo::start(max),
        }
    }

    fn command(&self, max: u8) -> Command {
        Command::EditSaturationPreset { id: self.id, max }
    }

    /// The maximum as it is now, once the mouse is up; `file`: what the preset's file holds.
    pub fn changed(&mut self, max: u8, file: Option<u8>) -> Option<Command> {
        let max = self.undo.changed(&max, file.as_ref())?;
        Some(self.command(max))
    }

    pub fn undo(&mut self, max: &mut u8) -> Option<Command> {
        let max = self.undo.undo(max)?;
        Some(self.command(max))
    }

    pub fn redo(&mut self, max: &mut u8) -> Option<Command> {
        let max = self.undo.redo(max)?;
        Some(self.command(max))
    }

    /// Cancel: back to the maximum its editing began with.
    pub fn back_to_start(&mut self) -> Option<Command> {
        let max = self.undo.back_to_start()?;
        Some(self.command(max))
    }
}

impl SaturationState {
    /// The window opens: with nothing moving it yet, it records at once.
    pub fn open(action: &Action) -> Self {
        Self {
            recording: Modifier::of(action).is_some_and(|m| m.by.is_none()),
            ..Self::default()
        }
    }

    /// The record button.
    pub fn record(&mut self) {
        self.recording = !self.recording;
        self.refused = None;
    }

    /// A name being typed keeps Escape.
    pub fn typing(&self) -> bool {
        self.naming.is_some() || self.renaming.is_some()
    }

    /// Ctrl + move or turn on `input`: the blue field takes it. A button moving an axis by steps stands for that axis; a button
    /// of a device whose knobs can be one says how to make it one, any other is let by (a lever's detent presses one).
    pub fn touched(
        &mut self,
        view: &DeviceView,
        own: InputRef,
        input: InputRef,
        action: &mut Action,
    ) {
        let trims = matches!(action.kind, ActionKind::Trim(_));
        let Some(by) = modifier::by_mut(action).filter(|_| self.recording) else {
            return;
        };
        let axis = (view.stepped.iter())
            .position(|a| a.moved_by(input))
            .map_or(input, stepped_input);
        if !saturation::can_move(axis) {
            if matches!(input.control, Control::Button(_)) && input.device.is_physical() {
                self.refused = Some(Refused::NotAnAxis);
            }
            return;
        }
        // What the merge itself reads, but a knob.
        let read = (merge_of(own).and_then(|m| view.merges.get(m)))
            .is_some_and(|m| m.from.contains(&axis) && stepped_of(axis).is_none());
        if axis == own || read {
            self.refused = Some(Refused::Itself);
            return;
        }
        let elsewhere = |t: &TrimLine| t.trim.by == Some(axis) && !t.axes.contains(&own);
        if let Some(i) = view.trims.iter().position(elsewhere).filter(|_| trims) {
            self.refused = Some(Refused::Trims(i));
            return;
        }
        *by = Some(axis);
        self.recording = false;
        self.refused = None;
    }

    /// Where the axis moving it is now (-1 … 1), and when it moves on its own next. While On, as the engine has it; while Off, a
    /// device's as read, a stepped one moved here from the middle. None: not read now, the curve alone.
    pub fn knob(
        &mut self,
        view: &DeviceView,
        live: &LiveInputs,
        by: InputRef,
        now: Duration,
    ) -> (Option<f64>, Option<Duration>) {
        if let Some(v) = live.axes.get(&by) {
            return (Some(*v), None);
        }
        let Some(axis) = stepped_of(by).and_then(|i| view.stepped.get(i)) else {
            return (None, None);
        };
        if live.zones_on.is_some() {
            return (None, None);
        }
        if self.trial_of != Some(by) {
            (self.trial, self.trial_of) = (Stepped::default(), Some(by));
        }
        let read = |input: InputRef| SteppedRead {
            button: Some(live.buttons.contains(&input)),
            clicks: live.clicks.get(&input).copied(),
        };
        let spec = &axis.spec;
        let buttons = [Some(spec.up), Some(spec.down), spec.reset];
        let times = crate::default_times::now();
        (self.trial).feed(buttons, spec.clicks, read, true, now, &times);
        (Some(self.trial.value()), self.trial.next())
    }

    /// The maximum typed, taken once it's one it can be; the text stays as typed.
    pub fn typed_max(&mut self, text: String) -> Option<u8> {
        let max = text.trim().parse::<u8>().ok().filter(|n| MAX.contains(n));
        self.typed = Some(text);
        max
    }
}

/// Where the slider is, 0 … 1.
pub fn slider(max: u8) -> f32 {
    let (few, many) = (f32::from(*MAX.start()), f32::from(*MAX.end()));
    (f32::from(max) - few) / (many - few)
}

/// The maximum with the slider there.
pub fn slid_to(at: f32) -> u8 {
    let (few, many) = (f32::from(*MAX.start()), f32::from(*MAX.end()));
    (few + at.clamp(0.0, 1.0) * (many - few)).round() as u8
}

/// The slider's arrows: this many % more.
pub fn slid_by(max: u8, steps: i32) -> u8 {
    let to = i32::from(max) + steps;
    to.clamp(i32::from(*MAX.start()), i32::from(*MAX.end())) as u8
}

/// The curve a saturation or a trim acts on, as its window draws it.
#[derive(Debug, Clone)]
pub struct Shaped {
    pub setup: AxisSetup,
    pub part: Option<(Travel, Travel)>,
    pub rest: Rest,
}

impl Shaped {
    /// The output at this strength, both on -1 … 1.
    pub fn at(&self, raw: f64, strength: f64) -> f64 {
        saturation::apply(&self.setup, self.part, self.rest, raw, strength)
    }

    /// The output with this trim, both on -1 … 1.
    pub fn trimmed(&self, raw: f64, offset: f64) -> f64 {
        let curve = self.at(raw, 0.0);
        trim::apply(
            &self.setup,
            self.part,
            curve,
            offset,
            self.reads_one_sided(),
        )
    }

    /// Whether the output is shown from 0. A game's throttle set up straight: from its idle, in and out.
    fn reads_one_sided(&self) -> bool {
        self.one_sided().1 || self.rest != Rest::Center
    }

    /// Whether the input and the output are shown from 0 at one end, or from the center.
    fn one_sided(&self) -> (bool, bool) {
        let output = self.setup.range == AxisRange::OneSided || self.part.is_some();
        (self.rest != Rest::Center && self.part.is_none(), output)
    }

    /// A raw input and its output in whole %, as the curve editor says them.
    /// The output with this many decimals.
    pub fn shown(&self, raw: f64, out: f64, decimals: u8) -> (f64, f64) {
        let shown = |v: f64, one_sided| match one_sided {
            true => (v + 1.0) * 50.0,
            false => v * 100.0,
        };
        (
            shown(raw.clamp(-1.0, 1.0), self.one_sided().0).round(),
            crate::live_lines::percent(out, self.reads_one_sided(), decimals),
        )
    }

    /// Where full comes, in % of the stroke.
    pub fn full_at(&self, strength: f64) -> f64 {
        (saturation::full_at(&self.setup, self.rest, strength) * 100.0).round()
    }
}

/// The graph's line: input and output, `n` + 1 of them.
pub fn line(output: impl Fn(f64) -> f64, n: usize) -> Vec<(f64, f64)> {
    (0..=n)
        .map(|i| -1.0 + 2.0 * i as f64 / n as f64)
        .map(|x| (x, output(x)))
        .collect()
}

/// What a saturation or a trim makes of its output now, as its key says it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Amount {
    /// In %.
    pub now: f64,
    pub max: u8,
    /// So each click of its knob shows.
    pub decimals: u8,
}

/// The decimals of what a knob makes, up to `max` %, so each of its clicks shows.
pub fn amount_decimals(view: &DeviceView, by: Option<InputRef>, max: u8) -> u8 {
    let knob = by.and_then(stepped_of).and_then(|i| view.stepped.get(i));
    knob.map_or(0, |k| {
        sidestick_core::stepped::trim_decimals(max, k.spec.clicks)
    })
}

/// "+ 12 %", "- 0.6 %": what a trim adds.
pub fn signed(w: &Words, offset: f64, decimals: u8) -> String {
    let n = crate::live_lines::percent(offset, false, decimals);
    let key = if n < 0.0 { "trim.down" } else { "trim.up" };
    w.get(key, &[("n", &w.number(n.abs(), decimals.into()))])
}

/// "Now: + 12 %.": what the knob adds.
pub fn now_trimmed(w: &Words, moved: bool, offset: f64, decimals: u8) -> String {
    if !moved {
        w.get("trim.now_unmoved", &[])
    } else if crate::live_lines::percent(offset, false, decimals) == 0.0 {
        w.get("trim.now_curve", &[])
    } else {
        w.get("trim.now", &[("amount", &signed(w, offset, decimals))])
    }
}

/// "Now: full at 80 % of the stroke.": what the knob makes of it.
pub fn now(w: &Words, curve: &Shaped, moved: bool, strength: f64) -> String {
    let percent = |x: f64| w.number(x.round(), 0);
    if !moved {
        w.get("saturation.now_unmoved", &[])
    } else if strength.abs() < 0.005 {
        w.get("saturation.now_curve", &[])
    } else if strength > 0.0 {
        w.get(
            "saturation.now_up",
            &[("n", &percent(curve.full_at(strength)))],
        )
    } else {
        w.get(
            "saturation.now_down",
            &[("n", &percent((1.0 + strength) * 100.0))],
        )
    }
}

/// "Load preset": linked to it, with its maximum, what moves it and the key it shows on in this profile; the first axis here to use
/// it keeps its own knob. As the profile's edit does ([`sidestick_core::saturation`]).
pub fn load(action: &mut Action, line: &SaturationPresetLine) {
    if let ActionKind::Saturation(s) = &mut action.kind {
        s.load(&line.preset);
        if let Some(by) = line.moved_by {
            s.by = by;
        }
        s.screen = line.screen.clone().map(Box::new);
    }
}

/// Its preset was deleted: the maximum and what moves it are its own, the key it showed on goes (EDGE_CASES G35).
pub fn deleted(action: &mut Action) {
    if let ActionKind::Saturation(s) = &mut action.kind {
        (s.preset, s.screen) = (None, None);
    }
}

/// "Save as preset": the action as it is now first, if not sent yet (the preset is made from the profile's), then the
/// preset. The window's copy is linked at once, so it sends nothing more.
pub fn save_as(
    action: &mut Action,
    sent: &mut Action,
    at: StackAt,
    index: usize,
    name: &str,
) -> Vec<Command> {
    let mut out = Vec::new();
    if action != sent {
        out.push(Command::StackEdit {
            at,
            edit: StackEdit::Replace(index, Box::new(action.clone())),
        });
    }
    let (id, name) = (new_id(), name.trim().to_string());
    if let ActionKind::Saturation(s) = &mut action.kind {
        s.preset = Some(PresetLink {
            id: Some(id),
            name: name.clone(),
        });
        s.was_preset = None;
    }
    out.push(Command::SaveSaturationPreset {
        at,
        index,
        id,
        name,
    });
    *sent = action.clone();
    out
}

/// The preset a link points at.
pub fn line_of<'a>(
    presets: &'a [SaturationPresetLine],
    link: &PresetLink,
) -> Option<&'a SaturationPresetLine> {
    presets.iter().find(|p| link.is(&p.preset))
}

/// Whether `name` is free, the preset `own` aside.
pub fn name_free(presets: &[SaturationPresetLine], name: &str, own: Option<PresetId>) -> bool {
    let others = (presets.iter())
        .filter(|p| Some(p.preset.id) != own)
        .map(|p| p.preset.name.as_str());
    sidestick_core::name_free(name, others)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MergeLine, MovedLine, SteppedLine, Target, UseInput, UseLine};
    use sidestick_core::axis::Deadzone;
    use sidestick_core::input::{Axis, DeviceId};
    use sidestick_core::output::{VJoyAxis, VJoyId};
    use sidestick_core::profile::{MergeHow, merge_input};
    use sidestick_core::saturation::Saturation;
    use sidestick_core::saturation::SaturationPreset;
    use sidestick_core::screen::{DeviceScreen, Screen, ScreenId};
    use sidestick_core::stepped::SteppedSpec;
    use sidestick_core::trim::Trim;

    const STICK: u128 = 1;
    const DECK: u128 = 2;

    fn input(d: u128, control: Control) -> InputRef {
        InputRef {
            device: DeviceId(uuid::Uuid::from_u128(d)),
            control,
        }
    }

    fn axis(a: Axis) -> InputRef {
        input(STICK, Control::Axis(a))
    }

    fn knob(n: u16) -> InputRef {
        input(DECK, Control::Button(n))
    }

    /// The deck's buttons 28 and 27 move the stepped axis 0; the stick's Y and that axis are merged.
    fn view() -> DeviceView {
        DeviceView {
            stepped: vec![SteppedLine {
                spec: SteppedSpec {
                    name: "Strength".into(),
                    up: knob(28),
                    down: knob(27),
                    reset: None,
                    clicks: 10,
                },
                breaks: Vec::new(),
                merge: None,
                moves: Vec::new(),
                set_by: 0,
            }],
            merges: vec![MergeLine {
                name: "Trimmed".into(),
                how: MergeHow::Max,
                from: [axis(Axis::Y), stepped_input(0)],
                breaks: Vec::new(),
                rest: None,
                readings: [None, None],
            }],
            ..DeviceView::default()
        }
    }

    fn action() -> Action {
        let to = VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        };
        Action::new(ActionKind::Saturation(Saturation::new(to.into())))
    }

    fn by(a: &Action) -> Option<InputRef> {
        Saturation::of(a).unwrap().by
    }

    fn key(n: u16) -> DeviceScreen {
        DeviceScreen {
            device: knob(1).device,
            screen: ScreenId::Button(n),
        }
    }

    #[test]
    fn the_blue_field_takes_an_axis_or_a_knob_made_one() {
        let v = view();
        let own = axis(Axis::X);
        let mut a = action();
        let mut s = SaturationState::open(&a);
        assert!(s.recording, "a new one records at once");
        // Itself; a button that isn't an axis yet, whatever its device; a knob alike.
        s.touched(&v, own, own, &mut a);
        assert_eq!(s.refused, Some(Refused::Itself));
        s.refused = None;
        s.touched(&v, own, input(STICK, Control::Button(3)), &mut a);
        assert_eq!((s.refused, by(&a)), (Some(Refused::NotAnAxis), None));
        s.refused = None;
        s.touched(&v, own, knob(30), &mut a);
        assert_eq!((s.refused, by(&a)), (Some(Refused::NotAnAxis), None));
        // The knob, either way.
        s.touched(&v, own, knob(27), &mut a);
        assert_eq!((s.refused, by(&a)), (None, Some(stepped_input(0))));
        assert!(!s.recording);
        // Not recording: left alone.
        s.touched(&v, own, axis(Axis::Z), &mut a);
        assert_eq!(by(&a), Some(stepped_input(0)));
        s.record();
        s.touched(&v, own, axis(Axis::Z), &mut a);
        assert_eq!(by(&a), Some(axis(Axis::Z)));
        assert!(!SaturationState::open(&a).recording);
        // On a merge: not the axis it reads, but a knob.
        s.record();
        s.touched(&v, merge_input(0), axis(Axis::Y), &mut a);
        assert_eq!(s.refused, Some(Refused::Itself));
        s.touched(&v, merge_input(0), knob(28), &mut a);
        assert_eq!(by(&a), Some(stepped_input(0)));
    }

    #[test]
    fn the_knob_is_the_engines_while_on_and_moved_here_while_off() {
        let v = view();
        let mut s = SaturationState::default();
        let mut live = LiveInputs::default();
        let ms = Duration::from_millis;
        let strength = stepped_input(0);
        // Off: from the middle, 10 clicks from end to end.
        assert_eq!(s.knob(&v, &live, strength, ms(0)), (Some(0.0), None));
        live.buttons.insert(knob(28));
        let (at, next) = s.knob(&v, &live, strength, ms(10));
        assert!((at.unwrap() - 0.2).abs() < 1e-9 && next.is_some());
        // On: where the engine has it; not there, its device gone.
        live.zones_on = Some(Default::default());
        assert_eq!(s.knob(&v, &live, strength, ms(20)).0, None);
        live.axes.insert(strength, -0.4);
        assert_eq!(s.knob(&v, &live, strength, ms(30)).0, Some(-0.4));
        // A device's axis: as read, or not.
        assert_eq!(s.knob(&v, &live, axis(Axis::Z), ms(40)).0, None);
        live.axes.insert(axis(Axis::Z), 1.0);
        assert_eq!(s.knob(&v, &live, axis(Axis::Z), ms(50)).0, Some(1.0));
    }

    #[test]
    fn the_slider_and_the_typed_number_stay_in_range() {
        assert_eq!((slider(5), slider(75)), (0.0, 1.0));
        for max in MAX {
            assert_eq!(slid_to(slider(max)), max);
        }
        assert_eq!((slid_by(74, 3), slid_by(6, -5)), (75, 5));
        let mut s = SaturationState::default();
        assert_eq!(s.typed_max("4".into()), None);
        assert_eq!(s.typed.as_deref(), Some("4"));
        assert_eq!(s.typed_max(" 45 ".into()), Some(45));
        assert_eq!(s.typed_max("80".into()), None);
    }

    #[test]
    fn what_it_says_is_what_the_graph_shows() {
        let w = Words::english();
        let mut curve = Shaped {
            setup: AxisSetup::default(),
            part: None,
            rest: Rest::Center,
        };
        let says = |c: &Shaped, k| now(&w, c, true, k);
        assert!(says(&curve, 0.2).contains("80"));
        assert!(says(&curve, -0.2).contains("80"));
        assert_ne!(says(&curve, 0.2), says(&curve, -0.2));
        assert_eq!(says(&curve, 0.001), says(&curve, 0.0));
        assert_ne!(now(&w, &curve, false, 0.0), says(&curve, 0.0));
        assert_eq!(curve.shown(0.8, curve.at(0.8, 0.2), 0), (80.0, 100.0));
        // An end deadzone: full was at 90 % already, 72 % now.
        curve.setup.deadzone = Deadzone::new(0.1, 0.0, 0.1).unwrap();
        assert_eq!(curve.full_at(0.2), 72.0);
        assert!((curve.at(0.72, 0.2) - 1.0).abs() < 1e-9 && curve.at(0.71, 0.2) < 1.0);
        // A lever: from 0 at its rest.
        curve.setup.range = AxisRange::OneSided;
        curve.rest = Rest::Low;
        assert_eq!(curve.shown(-1.0, curve.at(-1.0, 0.2), 0), (0.0, 0.0));
        assert_eq!(curve.shown(1.0, curve.at(1.0, -0.3), 0), (100.0, 70.0));
        assert_eq!(line(|x| curve.at(x, 0.2), 4).len(), 5);
        // Trimmed: in the lever's own %, never below its rest.
        assert_eq!(curve.shown(-1.0, curve.trimmed(-1.0, 0.12), 0), (0.0, 12.0));
        assert_eq!(curve.shown(-1.0, curve.trimmed(-1.0, -0.12), 0), (0.0, 0.0));
        let says = |k| now_trimmed(&w, true, k, 0);
        assert!(says(0.12).contains("+ 12 %") && says(-0.3).contains("- 30 %"));
        assert!(now_trimmed(&w, true, -0.006, 1).contains("- 0.6 %"));
        assert_eq!(says(0.001), says(0.0));
        assert_ne!(now_trimmed(&w, false, 0.0, 0), says(0.0));
    }

    /// A trim's field: a knob that trims this axis already (a second output, its merge) is taken, one that trims another isn't
    /// (EDGE_CASES T17). A saturation takes either.
    #[test]
    fn a_knob_trims_one_axis() {
        let mut v = view();
        let x = VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        };
        let mut trim = Trim::new(x.into());
        trim.by = Some(axis(Axis::Z));
        v.trims = vec![TrimLine {
            trim,
            axes: vec![merge_input(0), axis(Axis::Y)],
            line: MovedLine {
                kind: modifier::ModifierKind::Trim,
                place: UseLine {
                    profile: None,
                    device: "Stick".into(),
                    input: UseInput::Control(Control::Axis(Axis::Y)),
                    mode: None,
                },
                target: Target::VJoyAxis(x),
                mode: Default::default(),
                at: axis(Axis::Y),
            },
        }];
        let new = || Action::new(ActionKind::Trim(Trim::new(x.into())));
        let moved = |a: &Action| Modifier::of(a).and_then(|m| m.by);
        let mut a = new();
        let mut s = SaturationState::open(&a);
        assert!(s.recording, "a new one records at once");
        s.touched(&v, axis(Axis::X), axis(Axis::Z), &mut a);
        assert_eq!((s.refused, moved(&a)), (Some(Refused::Trims(0)), None));
        s.touched(&v, axis(Axis::X), knob(28), &mut a);
        assert_eq!((s.refused, moved(&a)), (None, Some(stepped_input(0))));
        for own in [axis(Axis::Y), merge_input(0)] {
            let mut a = new();
            SaturationState::open(&a).touched(&v, own, axis(Axis::Z), &mut a);
            assert_eq!(moved(&a), Some(axis(Axis::Z)));
        }
        let mut a = action();
        SaturationState::open(&a).touched(&v, axis(Axis::X), axis(Axis::Z), &mut a);
        assert_eq!(by(&a), Some(axis(Axis::Z)));
    }

    #[test]
    fn a_preset_is_saved_loaded_deleted_and_edited_for_all() {
        let at = StackAt {
            mode: Default::default(),
            input: axis(Axis::X),
            block: 0,
        };
        let line = SaturationPresetLine {
            preset: SaturationPreset {
                id: new_id(),
                name: "Strong".into(),
                max: 60,
            },
            moved_by: Some(Some(axis(Axis::Z))),
            screen: Some(Screen::built_in(key(12), "Strong")),
            shown_elsewhere: false,
            used_by: 2,
            profiles: 1,
            uses: Vec::new(),
        };
        let mut a = action();
        let mut sent = a.clone();
        load(&mut a, &line);
        let s = Saturation::of(&a).unwrap();
        assert_eq!((s.max, s.by), (60, Some(axis(Axis::Z))));
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)), "its key too");
        // Not used here yet: its own knob stays, its own key doesn't.
        let mut first = action();
        if let ActionKind::Saturation(s) = &mut first.kind {
            s.by = Some(stepped_input(0));
        }
        (first.kind).set_built_in(Some(Screen::built_in(key(13), "Mine")));
        let new_here = SaturationPresetLine {
            moved_by: None,
            screen: None,
            ..line.clone()
        };
        load(&mut first, &new_here);
        assert_eq!(by(&first), Some(stepped_input(0)));
        assert_eq!(Screen::of(&first), None);
        let lines = [line.clone()];
        assert!(line_of(&lines, s.preset.as_ref().unwrap()).is_some());
        // Deleted: its key goes, the rest stays.
        deleted(&mut a);
        let s = Saturation::of(&a).unwrap();
        assert_eq!((&s.preset, &s.screen), (&None, &None));
        assert_eq!((s.max, s.by), (60, Some(axis(Axis::Z))));
        // Not sent yet: its edit goes first, then the preset, linked here at once, its key the preset's.
        (a.kind).set_built_in(Some(Screen::built_in(key(13), "Mine")));
        let out = save_as(&mut a, &mut sent, at, 1, " Mine ");
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(13)));
        assert!(matches!(out[0], Command::StackEdit { .. }));
        assert!(
            matches!(&out[1], Command::SaveSaturationPreset { name, index: 1, .. } if name == "Mine")
        );
        assert_eq!(a, sent);
        assert!(Saturation::of(&a).unwrap().preset.is_some());
        assert!(!name_free(&lines, "strong", None));
        assert!(name_free(&lines, "strong", Some(line.preset.id)));
        // Edited for all: its own undo, Cancel back to the start.
        let mut e = PresetEdit::start(line.preset.id, 60);
        assert_eq!(e.changed(60, Some(60)), None);
        assert!(matches!(
            e.changed(40, Some(60)),
            Some(Command::EditSaturationPreset { max: 40, .. })
        ));
        let mut max = 40;
        assert!(e.undo(&mut max).is_some() && max == 60);
        assert!(e.redo(&mut max).is_some() && max == 40);
        assert!(matches!(
            e.back_to_start(),
            Some(Command::EditSaturationPreset { max: 60, .. })
        ));
    }
}
