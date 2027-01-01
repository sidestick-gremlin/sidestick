//! The dialog of an axis moved by steps, without egui (tested anywhere): its name, its buttons, its step and its "Try it"
//! bar (DESIGN.md "Encoder to axis"; sketch `docs/gui/encoder-to-axis.html`).

use std::time::Duration;

use sidestick_core::eval::{Stepped, SteppedRead};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::stepped::{CLICKS, CLICKS_DEFAULT, SteppedSpec};

use crate::model::{DeviceView, LiveInputs, SteppedCommand};

/// The three buttons, in the dialog's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Up,
    Down,
    Reset,
}

pub const FIELDS: [Field; 3] = [Field::Up, Field::Down, Field::Reset];

/// The dialog, open.
#[derive(Debug, Clone)]
pub struct SteppedForm {
    /// The axis edited (its place); None: a new one.
    pub editing: Option<usize>,
    pub name: String,
    /// Up, down, reset.
    pub buttons: [Option<InputRef>; 3],
    /// The field recording, the blue one: Ctrl + press fills it.
    pub waiting: Option<Field>,
    /// Why the last press didn't fill it.
    pub refused: Option<Refused>,
    pub clicks: u16,
    /// Its number as typed: anything until it reads as one.
    pub typed: String,
    /// "Delete" clicked: the dialog asks first.
    pub confirm_delete: bool,
    /// Asked straight from the menu: Cancel closes it, not back to the dialog.
    pub delete_only: bool,
    /// What the "Try it" bar shows: the window's own, from the middle, moved as the engine moves the real one.
    trial: Stepped,
}

/// Why a press didn't fill the blue field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The button moves another axis already, by its name.
    Elsewhere(String),
}

/// Why "Done" is grayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormProblem {
    NoName,
    NameTaken,
    /// Up or down not picked yet.
    Missing,
}

impl SteppedForm {
    /// "Make it an axis with another button…" on `first`: it fills "up", "down" waits for a press. Nothing guessed.
    pub fn create(view: &DeviceView, first: InputRef, base: &str) -> Self {
        Self::new(None, free_name(view, base), [Some(first), None, None])
    }

    /// "Edit…" on stepped axis `index`.
    pub fn edit(view: &DeviceView, index: usize) -> Option<Self> {
        let spec = &view.stepped.get(index)?.spec;
        let buttons = [Some(spec.up), Some(spec.down), spec.reset];
        let mut form = Self::new(Some(index), spec.name.clone(), buttons);
        form.waiting = None;
        form.set_clicks(spec.clicks);
        Some(form)
    }

    fn new(editing: Option<usize>, name: String, buttons: [Option<InputRef>; 3]) -> Self {
        Self {
            editing,
            name,
            buttons,
            waiting: Some(Field::Down),
            refused: None,
            clicks: CLICKS_DEFAULT,
            typed: CLICKS_DEFAULT.to_string(),
            confirm_delete: false,
            delete_only: false,
            trial: Stepped::default(),
        }
    }

    pub fn button(&self, field: Field) -> Option<InputRef> {
        self.buttons[field as usize]
    }

    /// Its record button: that field records, or stops.
    pub fn record(&mut self, field: Field) {
        self.waiting = (self.waiting != Some(field)).then_some(field);
        self.refused = None;
    }

    /// Its delete button.
    pub fn clear(&mut self, field: Field) {
        self.buttons[field as usize] = None;
        self.refused = None;
    }

    /// Whether there's something to swap: "up" or "down" has its button.
    pub fn can_swap(&self) -> bool {
        self.buttons[0].is_some() || self.buttons[1].is_some()
    }

    /// "Up" and "down" change places, picked in the wrong order. The one still to record goes with
    /// its empty field: made from its "down" button, it's "up" that waits after that.
    pub fn swap(&mut self) {
        self.buttons.swap(0, 1);
        self.refused = None;
        self.waiting = match self.waiting {
            Some(Field::Up) => Some(Field::Down),
            Some(Field::Down) => Some(Field::Up),
            other => other,
        };
    }

    /// Ctrl + press on `input`: the blue field takes it. A button another field has is left alone (a knob turned the wrong
    /// way: the field stays blue for the other one).
    pub fn pressed(&mut self, view: &DeviceView, input: InputRef) {
        let Some(field) = self.waiting else { return };
        if !matches!(input.control, Control::Button(_)) || self.buttons.contains(&Some(input)) {
            return;
        }
        let elsewhere = (view.stepped.iter().enumerate())
            .filter(|&(i, _)| Some(i) != self.editing)
            .find(|(_, a)| a.moved_by(input));
        self.refused = elsewhere.map(|(_, a)| Refused::Elsewhere(a.spec.name.clone()));
        if self.refused.is_some() {
            return;
        }
        self.buttons[field as usize] = Some(input);
        // After "up", "down" if it's still to record; nothing after that: a reset is only for who wants one.
        let down = field == Field::Up && self.buttons[1].is_none();
        self.waiting = down.then_some(Field::Down);
    }

    pub fn set_clicks(&mut self, clicks: u16) {
        self.clicks = clicks.clamp(*CLICKS.start(), *CLICKS.end());
        self.typed = self.clicks.to_string();
    }

    /// The number typed, taken once it's one the step can be; the text stays as typed.
    pub fn typed_changed(&mut self) {
        if let Ok(n) = self.typed.trim().parse::<u16>()
            && CLICKS.contains(&n)
        {
            self.clicks = n;
        }
    }

    /// Where the slider is: 0 at "Fine" (the most clicks), 1 at "Coarse". Each part of it changes the step as much.
    pub fn slider(&self) -> f32 {
        let (few, many) = (f32::from(*CLICKS.start()), f32::from(*CLICKS.end()));
        (many / f32::from(self.clicks)).ln() / (many / few).ln()
    }

    /// The slider moved there.
    pub fn slide_to(&mut self, at: f32) {
        let (few, many) = (f32::from(*CLICKS.start()), f32::from(*CLICKS.end()));
        self.set_clicks((many * (few / many).powf(at.clamp(0.0, 1.0))).round() as u16);
    }

    /// The slider's arrows: this many steps to "Coarse", a click at least each.
    pub fn slide_by(&mut self, steps: i32) {
        let at = self.slider() + steps as f32 / 50.0;
        let before = self.clicks;
        self.slide_to(at);
        if self.clicks == before {
            self.set_clicks(before.saturating_add_signed(if steps > 0 { -1 } else { 1 }));
        }
    }

    /// The step in % of the travel a click, and the seconds from end to end held.
    pub fn swept(&self) -> (f64, f64) {
        let clicks = f64::from(self.clicks);
        let every =
            crate::default_times::of(sidestick_core::times::TimeOf::StepEvery).as_secs_f64();
        ((20_000.0 / clicks).round() / 100.0, clicks * every)
    }

    /// The "Try it" bar brought to `now` with what the device does: its value, and when it moves on its own next.
    pub fn try_it(&mut self, live: &LiveInputs, now: Duration) -> (f64, Option<Duration>) {
        let read = |input: InputRef| SteppedRead {
            button: Some(live.buttons.contains(&input)),
            clicks: live.clicks.get(&input).copied(),
        };
        let times = crate::default_times::now();
        (self.trial).feed(self.buttons, self.clicks, read, true, now, &times);
        (self.trial.value(), self.trial.next())
    }

    pub fn problem(&self, view: &DeviceView) -> Option<FormProblem> {
        if self.name.trim().is_empty() {
            return Some(FormProblem::NoName);
        }
        let others = (view.stepped.iter().enumerate())
            .filter(|&(i, _)| Some(i) != self.editing)
            .map(|(_, a)| a.spec.name.as_str());
        if !sidestick_core::name_free(&self.name, others) {
            return Some(FormProblem::NameTaken);
        }
        let [up, down, _] = self.buttons;
        (up.is_none() || down.is_none()).then_some(FormProblem::Missing)
    }

    /// What "Done" sends (None while there's a problem).
    pub fn done(&self, view: &DeviceView) -> Option<SteppedCommand> {
        if self.problem(view).is_some() {
            return None;
        }
        let spec = SteppedSpec {
            name: self.name.trim().to_string(),
            up: self.buttons[0]?,
            down: self.buttons[1]?,
            reset: self.buttons[2],
            clicks: self.clicks,
        };
        Some(match self.editing {
            Some(index) => SteppedCommand::Edit { index, spec },
            None => SteppedCommand::Create(spec),
        })
    }
}

/// "Axis", "Axis 2"…: the first not taken.
fn free_name(view: &DeviceView, base: &str) -> String {
    let taken =
        |name: &str| (view.stepped.iter()).any(|a| sidestick_core::same_name(&a.spec.name, name));
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|name| !taken(name))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SteppedLine;
    use sidestick_core::input::DeviceId;

    fn button(device: u128, n: u16) -> InputRef {
        InputRef {
            device: DeviceId(uuid::Uuid::from_u128(device)),
            control: Control::Button(n),
        }
    }

    /// Device 1 can move axes, its 28 and 27 moving "Axis"; device 2 can't.
    fn view() -> DeviceView {
        DeviceView {
            stepped: vec![SteppedLine {
                spec: SteppedSpec {
                    name: "Axis".into(),
                    up: button(1, 28),
                    down: button(1, 27),
                    reset: None,
                    clicks: 40,
                },
                breaks: Vec::new(),
                merge: None,
                moves: Vec::new(),
                set_by: 0,
            }],
            ..DeviceView::default()
        }
    }

    #[test]
    fn up_and_down_swap_and_the_one_to_record_follows() {
        let v = view();
        let mut f = SteppedForm::create(&v, button(1, 30), "Axis");
        // Made from its "down" button: "up" waits for the other one, then nothing does.
        f.swap();
        assert_eq!(
            (f.button(Field::Up), f.button(Field::Down)),
            (None, Some(button(1, 30)))
        );
        assert_eq!(f.waiting, Some(Field::Up));
        f.pressed(&v, button(1, 29));
        assert_eq!(
            (f.button(Field::Up), f.waiting),
            (Some(button(1, 29)), None)
        );
        // Both there, a reset recording: it goes on.
        f.record(Field::Reset);
        f.swap();
        assert_eq!(f.button(Field::Up), Some(button(1, 30)));
        assert_eq!(f.button(Field::Down), Some(button(1, 29)));
        assert_eq!(f.waiting, Some(Field::Reset));
        f.clear(Field::Up);
        f.clear(Field::Down);
        assert!(!f.can_swap());
    }

    /// Any device's buttons, two devices for one axis too.
    #[test]
    fn its_buttons_can_be_any_devices() {
        let v = view();
        let mut f = SteppedForm::create(&v, button(2, 5), "Axis");
        f.pressed(&v, button(3, 6));
        assert_eq!(f.refused, None);
        assert_eq!(f.button(Field::Up), Some(button(2, 5)));
        assert_eq!(f.button(Field::Down), Some(button(3, 6)));
    }

    #[test]
    fn a_new_one_takes_its_button_as_up_and_waits_for_down() {
        let v = view();
        let mut f = SteppedForm::create(&v, button(1, 30), "Axis");
        assert_eq!((f.name.as_str(), f.clicks), ("Axis 2", 100));
        assert_eq!(f.waiting, Some(Field::Down));
        assert_eq!(f.problem(&v), Some(FormProblem::Missing));
        // Not a button moving another one: said why, "down" still waits.
        f.pressed(&v, button(1, 28));
        assert_eq!(f.refused, Some(Refused::Elsewhere("Axis".into())));
        // Turned the wrong way: "up" has it.
        f.pressed(&v, button(1, 30));
        assert_eq!(
            (f.button(Field::Down), f.waiting),
            (None, Some(Field::Down))
        );
        f.pressed(&v, button(1, 29));
        assert_eq!(
            (f.button(Field::Down), &f.refused),
            (Some(button(1, 29)), &None)
        );
        assert_eq!(f.waiting, None, "a reset is only for who wants one");
        f.pressed(&v, button(1, 23));
        assert_eq!(f.button(Field::Reset), None, "no blue field left");
        let Some(SteppedCommand::Create(spec)) = f.done(&v) else {
            panic!()
        };
        assert_eq!((spec.up, spec.down), (button(1, 30), button(1, 29)));
        assert_eq!(spec.reset, None);
    }

    #[test]
    fn its_names_and_buttons_are_checked() {
        let v = view();
        let mut f = SteppedForm::edit(&v, 0).unwrap();
        assert_eq!((f.problem(&v), f.waiting), (None, None));
        // Its own button moved to another of its fields: cleared first, then recorded.
        f.clear(Field::Down);
        assert_eq!(f.problem(&v), Some(FormProblem::Missing));
        f.record(Field::Reset);
        f.pressed(&v, button(1, 27));
        assert_eq!(
            (f.button(Field::Reset), f.waiting),
            (Some(button(1, 27)), None)
        );
        f.clear(Field::Reset);
        f.record(Field::Down);
        f.pressed(&v, button(1, 27));
        f.record(Field::Reset);
        f.record(Field::Reset);
        assert_eq!(f.waiting, None, "record again stops");
        assert!(matches!(
            f.done(&v),
            Some(SteppedCommand::Edit { index: 0, .. })
        ));
        f.name = " ".into();
        assert_eq!(f.problem(&v), Some(FormProblem::NoName));
        let mut other = SteppedForm::create(&v, button(1, 30), "Axis");
        other.name = "axis".into();
        assert_eq!(other.problem(&v), Some(FormProblem::NameTaken));
        // Up recorded again with down still there: nothing waits.
        f.record(Field::Up);
        f.pressed(&v, button(1, 1));
        assert_eq!((f.button(Field::Up), f.waiting), (Some(button(1, 1)), None));
    }

    #[test]
    fn the_step_is_one_number_slid_or_typed() {
        let v = view();
        let mut f = SteppedForm::create(&v, button(1, 30), "Axis");
        assert_eq!(f.swept(), (2.0, 10.0));
        f.slide_to(0.0);
        assert_eq!(f.clicks, 400);
        f.slide_to(1.0);
        assert_eq!((f.clicks, f.typed.as_str()), (10, "10"));
        f.slide_by(1);
        assert_eq!(f.clicks, 10, "no further");
        f.slide_by(-1);
        assert_eq!(f.clicks, 11, "a click at least");
        // Every place of the slider gives a number that comes back to it.
        for clicks in CLICKS {
            f.set_clicks(clicks);
            f.slide_to(f.slider());
            assert_eq!(f.clicks, clicks);
        }
        f.typed = "25".into();
        f.typed_changed();
        assert_eq!(f.clicks, 25);
        for typed in ["", "5", "4000", "a few"] {
            f.typed = typed.into();
            f.typed_changed();
            assert_eq!(f.clicks, 25, "{typed:?} left to finish");
        }
    }

    /// The bar moves as the engine's axis does: a press, a hold, a knob's clicks counted.
    #[test]
    fn the_bar_moves_with_the_device() {
        let v = view();
        let ms = Duration::from_millis;
        let mut f = SteppedForm::create(&v, button(1, 1), "Axis");
        f.buttons[1] = Some(button(1, 27));
        f.set_clicks(20);
        let mut live = LiveInputs::default();
        live.clicks.insert(button(1, 27), 500);
        assert_eq!(f.try_it(&live, ms(0)), (0.0, None), "a count is a start");
        live.buttons.insert(button(1, 1));
        assert_eq!(f.try_it(&live, ms(10)).0, 0.1);
        let (_, next) = f.try_it(&live, ms(20));
        assert_eq!(next, Some(ms(410)), "held: it goes on");
        assert_eq!(f.try_it(&live, ms(410)).0, 0.2);
        live.buttons.clear();
        live.clicks.insert(button(1, 27), 503);
        let (v, next) = f.try_it(&live, ms(420));
        assert!((v + 0.1).abs() < 1e-9, "{v}");
        assert_eq!(next, None);
    }
}
