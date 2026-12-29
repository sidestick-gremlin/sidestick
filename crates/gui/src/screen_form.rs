//! The Screen action's window and lines, without egui (tested anywhere): their words, what fills "Show on" and what the preview
//! shows (DESIGN.md "The Screen action"; sketch `docs/gui/screen-action.html`).

use sidestick_core::input::{Control, InputRef};
use sidestick_core::led::Color;
use sidestick_core::profile::{Action, ActionKind, part_travel, zone_of};
use sidestick_core::screen::{
    Blink, DeviceScreen, Face, Screen, ScreenId, ScreenShow, Shows, colors,
};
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
    match &s.shows {
        Shows::Text(t) if t.trim().is_empty() => match on_strip(s) {
            true => w.get("screen.its_bar", &[]),
            false => w.get("screen.its_number", &[]),
        },
        Shows::Text(t) => {
            let text = t.split_whitespace().collect::<Vec<_>>().join(" ");
            w.get("screen.quoted", &[("text", &text)])
        }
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

/// Its line in the stack, in parts: where (not on its own key), what, when.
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
    if s.held {
        let held = match of {
            ScreenValue::State => "screen.while_on",
            _ => "screen.while_held",
        };
        parts.push(w.get(held, &[]));
    }
    if on_strip(s) {
        let stays = crate::default_times::now().or(s.stays, TimeOf::Strip);
        let secs = crate::describe::number(w, stays.as_secs_f64());
        parts.push(w.get("screen.as_it_changes", &[("secs", &secs)]));
    }
    if let Some(b) = s.blink {
        parts.push(w.get(blink_key(Some(b)), &[]));
    }
    parts
}

pub fn blink_key(blink: Option<Blink>) -> &'static str {
    match blink {
        None => "screen.blink_no",
        Some(Blink::Slow) => "screen.blink_slow",
        Some(Blink::Fast) => "screen.blink_fast",
    }
}

/// "While held" as its choice says it: a zone or a game's state isn't held.
pub fn held_key(input: InputRef) -> &'static str {
    match zone_of(input).is_some() || input.device.is_game() {
        true => "screen.while_on_pick",
        false => "screen.while_held_pick",
    }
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

/// Another input's always there beside this one, always there too, in the same mode (another tells them apart, as the finding on
/// home says it): one hides the other for good.
pub fn hidden<'a>(
    screens: &'a Screens,
    on: DeviceScreen,
    this: (StackAt, usize),
    action: &Action,
) -> Option<&'a ScreenLine> {
    let always =
        action.enabled && Screen::of(action).is_some_and(|s| !s.held) && action.when.is_empty();
    // Its stack's own conditions, as the view has them.
    let stack = (screens.lines.iter())
        .find(|l| (l.at, l.index) == this)
        .is_none_or(|l| l.always);
    if !always || !stack || on.input() == Some(this.0.input) {
        return None;
    }
    others(screens, on, this).find(|l| {
        l.always
            && l.at.mode == this.0.mode
            && Some(l.input) != on.input()
            && l.input != this.0.input
    })
}

/// Of those showing on a key, whether two inputs are always there in one mode.
pub fn two_always(lines: &[&ScreenLine]) -> bool {
    let always = || lines.iter().filter(|l| l.always);
    always().any(|l| always().any(|o| o.at.mode == l.at.mode && o.input != l.input))
}

/// The screen's picture while its action is edited: its own colors, else the key's own actions'.
pub fn preview(
    screens: &Screens,
    this: (StackAt, usize),
    screen: &Screen,
    number: Option<f64>,
    unit: &str,
    limits: Option<(i64, i64)>,
) -> ScreenShow {
    let own = screen.on.into_iter().flat_map(|on| {
        let own: Vec<&Screen> = others(screens, on, this)
            .filter(|l| Some(l.input) == on.input())
            .map(|l| &l.screen)
            .collect();
        own.into_iter().rev()
    });
    let (color, background) = colors(
        std::iter::once(screen)
            .chain(own)
            .map(|s| (s.color, s.background)),
    );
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
        color,
        background,
        blink: (screen.blink).map(|b| b.length(&crate::default_times::now())),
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

/// A color's word on its button: "white", "what's under". On a screen "off" is black.
pub fn color_word(w: &Words, color: Option<Color>) -> String {
    match color {
        None => w.get("screen.under", &[]),
        Some(Color::OFF) => w.get("screen.black", &[]),
        Some(c) => crate::led_canvas::color_name(w, c),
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

    fn line_of(input: InputRef, screen: Screen, always: bool) -> ScreenLine {
        ScreenLine {
            screen,
            input,
            from: crate::model::Driver::Zone("Test".into()),
            at: at(input),
            index: 0,
            of: ScreenValue::Axis,
            always,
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
            held: false,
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
        (s.held, s.blink) = (true, Some(Blink::Slow));
        assert_eq!(said(&s, true), "\"Trim off\", while held, slow blink");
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

    #[test]
    fn two_always_there_on_one_screen_are_said() {
        let (rz, speed) = (
            input(1, Control::Axis(Axis::Rz)),
            input(3, Control::Number(1)),
        );
        let k12 = input(2, Control::Button(12));
        let on = Some(key(12));
        let screens = deck(vec![
            line_of(k12, text(on, "Key"), true),
            line_of(speed, text(on, "Speed"), true),
            line_of(rz, text(on, "Trim"), true),
        ]);
        let mut a = Action::new(ActionKind::Screen(text(on, "Trim")));
        let this = (at(rz), 0);
        assert_eq!(hidden(&screens, key(12), this, &a).unwrap().input, speed);
        assert_eq!(others(&screens, key(12), this).count(), 2);
        // Off, it hides nothing.
        a.enabled = false;
        assert!(hidden(&screens, key(12), this, &a).is_none(), "turned off");
        a.enabled = true;
        // In another mode, only one of them shows.
        let mut trim = deck(vec![
            line_of(speed, text(on, "Speed"), true),
            line_of(rz, text(on, "Trim"), true),
        ]);
        assert!(two_always(&trim.lines.iter().collect::<Vec<_>>()));
        trim.lines[0].at.mode = ModeId(1);
        assert!(hidden(&trim, key(12), this, &a).is_none(), "another mode");
        assert!(!two_always(&trim.lines.iter().collect::<Vec<_>>()));
        // The key's own is the base: nothing hidden for good that the user didn't mean.
        assert!(hidden(&screens, key(12), (at(k12), 0), &a).is_none());
        if let ActionKind::Screen(s) = &mut a.kind {
            s.held = true;
        }
        assert!(
            hidden(&screens, key(12), this, &a).is_none(),
            "it comes and goes"
        );
    }

    #[test]
    fn the_preview_has_the_keys_colors_and_the_curves_value() {
        let blue = "medium blue".parse().unwrap();
        let k12 = input(2, Control::Button(12));
        let rz = input(1, Control::Axis(Axis::Rz));
        let mut own = text(Some(key(12)), "Trim off");
        own.background = Some(blue);
        let screens = deck(vec![line_of(k12, own, true)]);
        let value = Screen::new(rz, Some(key(12)));
        let shown = preview(
            &screens,
            (at(rz), 0),
            &value,
            Some(-12.4),
            "%",
            Some((-100, 100)),
        );
        assert_eq!(shown.background, Some(blue));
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
