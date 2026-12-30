//! The Screen action's window and lines, without egui (tested anywhere): their words, what fills "Show on" and what the preview
//! shows (DESIGN.md "The Screen action"; sketch `docs/gui/screen-action.html`).

use sidestick_core::input::{Control, InputRef};
use sidestick_core::led::Color;
use sidestick_core::profile::{Action, ActionKind, LedLine, LedTarget, part_travel};
use sidestick_core::screen::{DeviceScreen, Face, Screen, ScreenId, ScreenShow, Shows};
use sidestick_core::stack_edit::StackAt;
use sidestick_core::times::TimeOf;
use sidestick_core::travel::{Reading, Travel};

use crate::i18n::Words;
use crate::model::{DeviceView, Driver, LiveInputs, ScreenLine, ScreenValue, Screens};

/// What the window remembers between frames.
#[derive(Debug, Clone, Default)]
pub struct ScreenState {
    /// The field is blue: Ctrl + press fills it.
    pub recording: bool,
    /// The last input pressed has no screen.
    pub refused: bool,
}

impl ScreenState {
    /// The window opens: with no screen picked yet, it records at once.
    pub fn open(action: &Action) -> Self {
        Self {
            recording: Screen::of(action).is_some_and(|s| s.on.is_none()),
            refused: false,
        }
    }

    pub fn record(&mut self) {
        self.recording = !self.recording;
        self.refused = false;
    }

    /// Ctrl + press on `input`: the blue field takes it when it has a screen. Only a press says "no screen": an axis that moves
    /// under the hand is let by.
    pub fn touched(&mut self, screens: &Screens, input: InputRef, action: &mut Action) {
        let ActionKind::Screen(s) = &mut action.kind else {
            return;
        };
        if !self.recording {
            return;
        }
        match screen_at(screens, input) {
            Some(on) => {
                s.on = Some(on);
                self.recording = false;
                self.refused = false;
            }
            None => self.refused |= matches!(input.control, Control::Button(_)),
        }
    }

    /// Ctrl + a finger on a strip's part: the blue field takes it.
    pub fn landed(&mut self, screens: &Screens, on: DeviceScreen, action: &mut Action) {
        let has =
            |d: &crate::model::ScreenDevice| d.id == on.device && d.screens.contains(&on.screen);
        if let ActionKind::Screen(s) = &mut action.kind
            && self.recording
            && screens.devices.iter().any(has)
        {
            s.on = Some(on);
            (self.recording, self.refused) = (false, false);
        }
    }
}

/// Whether it shows on a strip's part: as it changes, then the strip's own bar again.
pub fn on_strip(s: &Screen) -> bool {
    s.on.is_some_and(|on| on.screen.is_strip())
}

/// The screen on an input, if it has one.
pub fn screen_at(screens: &Screens, input: InputRef) -> Option<DeviceScreen> {
    let device = screens.devices.iter().find(|d| d.id == input.device)?;
    (device.screens.iter())
        .map(|&screen| DeviceScreen {
            device: device.id,
            screen,
        })
        .find(|s| s.input() == Some(input))
}

/// "Loupedeck Live · Button 12", "Loupedeck Live · Left strip, top".
pub fn place(w: &Words, device: &str, screen: ScreenId) -> String {
    let input = match screen {
        ScreenId::Button(n) => crate::describe::input(w, Control::Button(n)),
        ScreenId::Strip(side, third) => w.get(
            &format!("screen.strip.{}.{}", side.word(), third.word()),
            &[],
        ),
    };
    w.get("merge.axis", &[("device", device), ("input", &input)])
}

/// What it shows, in a few words: `"Trim off"`, `"Trim", what the game gets`.
pub fn what(w: &Words, s: &Screen, of: ScreenValue) -> String {
    let words = |t: &str| match t.trim().is_empty() {
        true if on_strip(s) => w.get("screen.its_bar", &[]),
        true => w.get("screen.its_number", &[]),
        false => {
            let text = t.split_whitespace().collect::<Vec<_>>().join(" ");
            w.get("screen.quoted", &[("text", &text)])
        }
    };
    match &s.shows {
        Shows::Text(t) => match s.again.as_deref().filter(|a| !a.trim().is_empty()) {
            Some(again) => {
                let then = match of {
                    ScreenValue::State => "screen.then_on",
                    _ => "screen.then",
                };
                w.get(then, &[("first", &words(t)), ("second", &words(again))])
            }
            None => words(t),
        },
        Shows::Value { name, raw, .. } => {
            let value = match of {
                ScreenValue::Output if !raw => "screen.what_game",
                ScreenValue::Output | ScreenValue::Axis | ScreenValue::State => "screen.where",
                ScreenValue::Game => "screen.its_value",
            };
            let value = w.get(value, &[]);
            match name.trim() {
                "" => value,
                name => w.get("screen.named", &[("name", name), ("value", &value)]),
            }
        }
    }
}

/// Where a Screen action is: "Throttle Rz axis", a game's input by its name ("MSFS Airspeed").
pub fn from(w: &Words, view: &DeviceView, l: &ScreenLine) -> String {
    match (&l.from, crate::game_lines::find(&view.games, l.input)) {
        (Driver::Input { device, .. }, Some(g)) => {
            let input = crate::game_lines::name(w, g);
            w.get("device.by_input", &[("device", device), ("input", &input)])
        }
        (from, _) => crate::describe::driver(w, from),
    }
}

/// On a key's own stack: the other inputs showing on its screen.
pub fn on_key(view: &DeviceView) -> Vec<&ScreenLine> {
    let (Some(device), Some(control)) = (view.device, view.input) else {
        return Vec::new();
    };
    let input = InputRef { device, control };
    let Some(on) = screen_at(&view.screens, input) else {
        return Vec::new();
    };
    (view.screens.lines.iter())
        .filter(|l| l.screen.on == Some(on) && l.input != input)
        .collect()
}

/// Its line in the stack, in parts: where (not on its own key), what, how long.
pub fn line(
    w: &Words,
    s: &Screen,
    device: Option<&str>,
    own: bool,
    of: ScreenValue,
) -> Vec<String> {
    let mut parts = Vec::new();
    match (s.on, device) {
        (Some(on), Some(device)) if !own => parts.push(place(w, device, on.screen)),
        (Some(_), _) => {}
        (None, _) => parts.push(w.get("screen.no_screen", &[])),
    }
    parts.push(what(w, s, of));
    if on_strip(s) {
        let stays = crate::default_times::now().or(s.stays, TimeOf::Strip);
        let secs = crate::describe::number(w, stays.as_secs_f64());
        parts.push(w.get("screen.as_it_changes", &[("secs", &secs)]));
    }
    parts
}

/// The other actions showing on this one's screen, in the profile's order.
pub fn others(
    screens: &Screens,
    on: DeviceScreen,
    (at, index): (StackAt, usize),
) -> impl Iterator<Item = &ScreenLine> {
    (screens.lines.iter())
        .filter(move |l| l.screen.on == Some(on) && (l.at, l.index) != (at, index))
}

/// Another on this one's screen in the same mode: one hides the other for good.
pub fn hidden<'a>(
    screens: &'a Screens,
    on: DeviceScreen,
    this: (StackAt, usize),
    action: &Action,
) -> Option<&'a ScreenLine> {
    others(screens, on, this).find(|l| action.enabled && l.at.mode == this.0.mode)
}

/// Whether two of those showing on a screen are in one mode.
pub fn two_in_one_mode(screens: &Screens, on: DeviceScreen) -> bool {
    let all = || screens.lines.iter().filter(|l| l.screen.on == Some(on));
    all().any(|l| all().any(|o| o.at.mode == l.at.mode && (o.at, o.index) != (l.at, l.index)))
}

/// The color its key ends on while its first text shows. None: no light of its own there.
pub fn light(s: &Screen) -> Option<Color> {
    let last = s.light.off.iter().rev().find_map(|l| match l {
        LedLine::Show { targets, show } if targets.contains(&LedTarget::ThisKey) => Some(show),
        _ => None,
    })?;
    match last.settled() {
        sidestick_core::led::LedState::Solid(c)
        | sidestick_core::led::LedState::Blink { color: c, .. } => Some(c),
        sidestick_core::led::LedState::Sequence(_) => None,
    }
}

/// The screen's words while its action is edited.
pub fn preview(
    screen: &Screen,
    number: Option<f64>,
    unit: &str,
    limits: Option<(i64, i64)>,
) -> ScreenShow {
    let face = match &screen.shows {
        Shows::Text(t) => Face::Text(
            match (t.trim(), screen.on.and_then(|on| on.screen.number())) {
                ("", Some(n)) => n.to_string().into(),
                (t, _) => t.into(),
            },
        ),
        Shows::Value { name, decimals, .. } => {
            let decimals = if limits.is_some() { 0 } else { *decimals };
            let ten = 10i64.pow(u32::from(decimals));
            let number = number.map(|n| (n * ten as f64).round() as i64);
            let now = number.unwrap_or(0);
            Face::Value {
                name: name.trim().into(),
                unit: unit.into(),
                number,
                decimals,
                widest: limits.unwrap_or((now.min(0), now.max(100 * ten))),
            }
        }
    };
    ScreenShow {
        face,
        background: screen.background,
        stays: None,
    }
}

/// An axis's value for the preview, in %, and what it can read. `outputs`: the stack's other actions; the last curve's on shapes
/// it, as the engine's when it's the one live.
pub fn axis_value(
    raw: Option<f64>,
    where_it_is: bool,
    reading: Reading,
    outputs: &[Action],
) -> (Option<f64>, (i64, i64)) {
    let shown = |v: Option<f64>, reading: Reading| {
        let limits = if reading.is_some() {
            (0, 100)
        } else {
            (-100, 100)
        };
        let v = v.map(|v| Travel::from_raw(v.clamp(-1.0, 1.0)).shown(reading));
        (v, limits)
    };
    let curve = (outputs.iter().rev())
        .filter(|a| a.enabled)
        .find_map(|a| match &a.kind {
            ActionKind::Axis { setup, .. } => Some((setup, a.part)),
            _ => None,
        });
    let Some((setup, part)) = curve.filter(|_| !where_it_is) else {
        return shown(raw, reading);
    };
    let one_sided = part.is_some() || setup.range == sidestick_core::axis::AxisRange::OneSided;
    let out = raw.map(|v| match part {
        Some(part) => setup.apply_travel(part_travel(v, part)),
        None => setup.apply(v),
    });
    shown(out, one_sided.then_some(false))
}

/// What a value reads now: (the number, its unit, what it can read when that's known).
pub fn value_now(
    view: &DeviceView,
    live: &LiveInputs,
    at: StackAt,
    raw: Option<f64>,
    where_it_is: bool,
    outputs: &[Action],
) -> (Option<f64>, String, Option<(i64, i64)>) {
    if let Control::Number(_) = at.input.control {
        let now = live.numbers.get(&at.input).copied();
        let unit = crate::game_lines::find(&view.games, at.input).and_then(|g| g.unit.as_ref());
        let unit = unit.map_or("", |u| match now == Some(1.0) {
            true => u.one.as_str(),
            false => u.many.as_str(),
        });
        return (now, unit.to_string(), None);
    }
    let (now, limits) = axis_value(raw, where_it_is, view.reading, outputs);
    (now, "%".into(), Some(limits))
}

/// A strip's color's word on its button: "white". On a screen "off" is black.
pub fn color_word(w: &Words, color: Color) -> String {
    match color {
        Color::OFF => w.get("screen.black", &[]),
        c => crate::led_canvas::color_name(w, c),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ScreenDevice;
    use sidestick_core::axis::{AxisRange, AxisSetup};
    use sidestick_core::input::{Axis, DeviceId};
    use sidestick_core::output::{VJoyAxis, VJoyId};
    use sidestick_core::profile::{ItemId, ModeId};
    use sidestick_core::screen::{Side, Third};

    fn id(n: u128) -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(n))
    }

    fn input(device: u128, control: Control) -> InputRef {
        InputRef {
            device: id(device),
            control,
        }
    }

    fn key(n: u16) -> DeviceScreen {
        DeviceScreen {
            device: id(2),
            screen: ScreenId::Button(n),
        }
    }

    fn at(input: InputRef) -> StackAt {
        StackAt {
            mode: ModeId::DEFAULT,
            input,
            block: 0,
        }
    }

    fn line_of(input: InputRef, screen: Screen) -> ScreenLine {
        ScreenLine {
            screen,
            input,
            from: crate::model::Driver::Zone("Test".into()),
            at: at(input),
            index: 0,
            of: ScreenValue::Axis,
            place: input,
            mode: ItemId(0),
        }
    }

    fn part() -> DeviceScreen {
        DeviceScreen {
            device: id(2),
            screen: ScreenId::Strip(Side::Left, Third::Top),
        }
    }

    fn deck(lines: Vec<ScreenLine>) -> Screens {
        Screens {
            devices: vec![ScreenDevice {
                id: id(2),
                label: "Loupedeck Live".into(),
                screens: (9..=20)
                    .map(ScreenId::Button)
                    .chain([part().screen])
                    .collect(),
            }],
            lines,
        }
    }

    fn text(on: Option<DeviceScreen>, t: &str) -> Screen {
        Screen {
            shows: Shows::Text(t.into()),
            ..Screen::new(input(1, Control::Button(1)), on)
        }
    }

    #[test]
    fn its_line_says_where_what_and_when() {
        let w = Words::english();
        let mut s = text(Some(key(12)), "Trim\noff");
        let said = |s: &Screen, own| {
            line(&w, s, Some("Loupedeck Live"), own, ScreenValue::Output).join(", ")
        };
        assert_eq!(said(&s, true), "\"Trim off\"");
        assert_eq!(said(&s, false), "Loupedeck Live · Button 12, \"Trim off\"");
        s.again = Some("Trim\non".into());
        assert_eq!(said(&s, true), "\"Trim off\", then \"Trim on\"");
        let state = line(&w, &s, None, true, ScreenValue::State).join(", ");
        assert_eq!(state, "\"Trim off\", \"Trim on\" while it's on");
        // Empty: the same words, only the light changes.
        s.again = Some(" ".into());
        assert_eq!(said(&s, true), "\"Trim off\"");
        let mut v = Screen::new(input(1, Control::Axis(Axis::Rz)), None);
        assert_eq!(said(&v, false), "no screen picked yet, what the game gets");
        v.shows = Shows::Value {
            name: "Trim".into(),
            raw: true,
            decimals: 0,
        };
        v.on = Some(key(12));
        assert_eq!(said(&v, true), "\"Trim\", where it is");
        assert_eq!(said(&text(Some(key(9)), " "), true), "the key's number");
        // On a strip: how long it stays.
        v.on = Some(part());
        assert_eq!(
            said(&v, false),
            "Loupedeck Live · Left strip, top, \"Trim\", where it is, as it changes, 1.5 s"
        );
        let mut empty = text(Some(part()), "");
        empty.stays = Some(std::time::Duration::from_secs(4));
        assert!(said(&empty, true).ends_with("the strip's bar, as it changes, 4 s"));
    }

    /// Where the finger lands fills the field, only while it's blue; the strip's axis moving under it doesn't.
    #[test]
    fn a_finger_on_a_strip_fills_the_field_with_its_part() {
        let screens = deck(Vec::new());
        let mut a = Action::new(ActionKind::Screen(text(None, "a")));
        let mut state = ScreenState::open(&a);
        let other = DeviceScreen {
            device: id(7),
            ..part()
        };
        state.landed(&screens, other, &mut a);
        assert!(state.recording, "a device out of the profile");
        state.landed(&screens, part(), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(part()));
        assert!(!state.recording);
        state.touched(&screens, input(2, Control::Button(12)), &mut a);
        state.record();
        state.touched(&screens, input(2, Control::Axis(Axis::Slider0)), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(part()));
        state.touched(&screens, input(2, Control::Button(12)), &mut a);
        state.landed(&screens, part(), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)), "not recording");
    }

    #[test]
    fn ctrl_press_fills_the_field_with_a_key_that_has_a_screen() {
        let screens = deck(Vec::new());
        let mut a = Action::new(ActionKind::Screen(text(None, "a")));
        let mut state = ScreenState::open(&a);
        assert!(state.recording, "nothing picked: it waits for a press");
        state.touched(&screens, input(2, Control::Axis(Axis::Slider0)), &mut a);
        assert!(!state.refused, "a strip brushed on the way");
        state.touched(&screens, input(2, Control::Button(3)), &mut a);
        assert!(state.refused && state.recording, "a round button has none");
        state.touched(&screens, input(2, Control::Button(12)), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)));
        assert!(!state.recording && !state.refused);
        state.touched(&screens, input(2, Control::Button(13)), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)), "not recording");
    }

    /// One per key and mode: another in the same mode is said, one in another mode or turned off isn't.
    #[test]
    fn two_in_one_mode_on_one_screen_are_said() {
        let rz = input(1, Control::Axis(Axis::Rz));
        let k12 = input(2, Control::Button(12));
        let on = Some(key(12));
        let mut screens = deck(vec![
            line_of(k12, text(on, "Key")),
            line_of(rz, text(on, "Trim")),
        ]);
        let mut a = Action::new(ActionKind::Screen(text(on, "Trim")));
        let this = (at(rz), 0);
        assert_eq!(hidden(&screens, key(12), this, &a).unwrap().input, k12);
        assert_eq!(others(&screens, key(12), this).count(), 1);
        assert!(two_in_one_mode(&screens, key(12)));
        a.enabled = false;
        assert!(hidden(&screens, key(12), this, &a).is_none(), "turned off");
        a.enabled = true;
        screens.lines[0].at.mode = ModeId(1);
        assert!(
            hidden(&screens, key(12), this, &a).is_none(),
            "another mode"
        );
        assert!(!two_in_one_mode(&screens, key(12)));
    }

    #[test]
    fn the_preview_has_its_light_and_the_curves_value() {
        let blue: Color = "medium blue".parse().unwrap();
        let rz = input(1, Control::Axis(Axis::Rz));
        let mut value = Screen::new(rz, Some(key(12)));
        assert_eq!(light(&value), None);
        value.light.off = vec![LedLine::Show {
            targets: vec![LedTarget::ThisKey],
            show: sidestick_core::led::LedState::Solid(blue),
        }];
        assert_eq!(light(&value), Some(blue));
        let shown = preview(&value, Some(-12.4), "%", Some((-100, 100)));
        let Face::Value { number, widest, .. } = shown.face else {
            panic!("a value")
        };
        assert_eq!((number, widest), (Some(-12), (-100, 100)));
        // The curve's output, or where the axis is.
        let to = |setup| {
            Action::new(ActionKind::Axis {
                setup,
                target: VJoyAxis {
                    device: VJoyId(1),
                    axis: Axis::X,
                }
                .into(),
            })
        };
        let turned = to(AxisSetup {
            invert: true,
            ..AxisSetup::default()
        });
        let lever = to(AxisSetup {
            range: AxisRange::OneSided,
            ..AxisSetup::default()
        });
        let v = |raw, here, outputs: &[Action]| axis_value(Some(raw), here, None, outputs);
        assert_eq!(
            v(0.5, false, std::slice::from_ref(&turned)),
            (Some(-50.0), (-100, 100))
        );
        assert_eq!(
            v(0.5, true, std::slice::from_ref(&turned)),
            (Some(50.0), (-100, 100))
        );
        assert_eq!(v(0.0, false, &[turned, lever]), (Some(50.0), (0, 100)));
        assert_eq!(v(0.5, false, &[]), (Some(50.0), (-100, 100)), "no output");
    }
}
