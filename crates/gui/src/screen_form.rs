//! The Screen action's window and lines, without egui (tested anywhere): their words, what fills "Show on" and what the preview
//! shows (DESIGN.md "The Screen action"; sketch `docs/gui/screen-action.html`).

use sidestick_core::input::{Control, InputRef};
use sidestick_core::led::{Color, DeviceLed, KeyPart, LedState};
use sidestick_core::led_preset::LedPreset;
use sidestick_core::preset_store::PresetLink;
use sidestick_core::profile::{Action, ActionKind, ItemId, LedLine, LedTarget, part_travel};
use sidestick_core::screen::{
    DeviceScreen, Face, Screen, ScreenId, ScreenLight, ScreenShow, Shows,
};
use sidestick_core::stack_edit::StackAt;
use sidestick_core::times::TimeOf;
use sidestick_core::travel::{Reading, Travel};

use crate::i18n::Words;
use crate::model::{
    DeviceView, Driver, KeyLit, LedPaint, LiveInputs, PaintFrom, ScreenLine, ScreenValue, Screens,
};

/// What the window remembers between frames.
#[derive(Debug, Clone, Default)]
pub struct ScreenState {
    /// The field is blue: Ctrl + press fills it.
    pub recording: bool,
    /// Why the last pick wasn't taken.
    pub refused: Option<Refused>,
    /// The second text and its light, while its box is unticked: ticked again before the window closes, they're back.
    kept: Kept,
    /// Its LED's editor, open over the window.
    pub light: Option<LightEdit>,
    /// What lights its key: the lists, "+" and another input's LED editor.
    pub lights: crate::key_lights::LightsState,
    /// A link clicked: the window closes and the view goes there.
    pub go: Option<(ItemId, InputRef)>,
}

/// A second text put aside, and its light's list when the Screen had a light then.
type Kept = Option<(String, Option<Vec<LedLine>>)>;

/// The LED editor open over the window: what its Cancel puts back.
#[derive(Debug, Clone)]
pub struct LightEdit {
    light: ScreenLight,
    /// A toggle preset loaded ticks the second text.
    again: Option<String>,
    kept: Kept,
    /// Just opened: put on top of the window.
    pub fresh: bool,
    /// Opened by "+" on a preset's light: nothing was added, it says why.
    pub preset: bool,
    /// The part it opens on, from the second text's list or the first's.
    pub at: Option<(KeyPart, bool)>,
}

/// Why a pick wasn't taken for "Show on".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// What was pressed has no screen.
    NoScreen,
    /// It has a Screen already in this mode: one per key and mode.
    Taken(DeviceScreen),
}

impl ScreenState {
    /// The window opens: with no screen picked yet, it records at once.
    pub fn open(action: &Action) -> Self {
        Self {
            recording: Screen::of(action).is_some_and(|s| s.on.is_none()),
            ..Self::default()
        }
    }

    pub fn record(&mut self) {
        self.recording = !self.recording;
        self.refused = None;
    }

    /// A pick for "Show on", clicked or pressed: refused when another has it in this mode, the field left as it was.
    pub fn pick(
        &mut self,
        screens: &Screens,
        this: (StackAt, usize),
        on: DeviceScreen,
        action: &mut Action,
    ) {
        let ActionKind::Screen(s) = &mut action.kind else {
            return;
        };
        if s.on != Some(on) && taken(screens, on, this).is_some() {
            self.refused = Some(Refused::Taken(on));
            return;
        }
        s.on = Some(on);
        (self.recording, self.refused) = (false, None);
    }

    /// Its window opens just added, with no key: when its own is another input's in this mode, it says so.
    pub fn opened_on_taken(&mut self, screens: &Screens, this: (StackAt, usize), action: &Action) {
        let input = this.0.input;
        self.refused = (Screen::of(action).filter(|s| s.on.is_none()))
            .and_then(|_| screen_at(screens, input))
            .filter(|on| taken(screens, *on, this).is_some_and(|l| l.input != input))
            .map(Refused::Taken);
    }

    /// The second text's box ticked or not. Ticked, it says the same as the first, on the same light: nothing changes until the user
    /// changes it. Its light a preset's (`preset`): the preset's lists as it's read ([`LedPreset`] on a Screen).
    pub fn set_again(&mut self, s: &mut Screen, on: bool, preset: Option<&LedPreset>) {
        if on {
            let (text, lines) = self.kept.take().unwrap_or_default();
            s.again = Some(text);
            s.light.lines = lines.unwrap_or_else(|| s.light.off.clone());
        } else if let Some(text) = s.again.take() {
            let had = has_light(s);
            let lines = std::mem::take(&mut s.light.lines);
            self.kept = Some((text, had.then_some(lines)));
        }
        if let Some(p) = preset {
            (s.light.lines, s.light.off) = match s.again {
                Some(_) => (p.lines.clone(), p.off.clone()),
                None => (Vec::new(), p.lines.clone()),
            };
        }
    }

    /// Its own light's editor opens. `add`: "+" on that part, a new line on it, green, on the second text when there is one (pressed,
    /// lit); a preset's gets none.
    pub fn open_light(&mut self, s: &mut Screen, add: Option<KeyPart>) {
        (self.recording, self.refused) = (false, None);
        let preset = s.light.preset.is_some();
        self.light = Some(LightEdit {
            light: s.light.clone(),
            again: s.again.clone(),
            kept: self.kept.clone(),
            fresh: true,
            preset: preset && add.is_some(),
            at: add.map(|part| (part, s.again.is_some())),
        });
        if let Some(part) = add.filter(|_| !preset) {
            let list = match s.again {
                Some(_) => &mut s.light.lines,
                None => &mut s.light.off,
            };
            list.push(LedLine::Show {
                targets: vec![LedTarget::ThisKey(part)],
                show: LedState::Solid(crate::led_steps::NEW_COLOR),
            });
        }
    }

    /// Its LED editor closes. `cancel`: the light and the second text as they were.
    pub fn close_light(&mut self, s: &mut Screen, cancel: bool) {
        let Some(mut was) = self.light.take() else {
            return;
        };
        if cancel {
            keep_name(&s.light, &mut was.light);
            (s.light, s.again, self.kept) = (was.light, was.again, was.kept);
        } else if s.light.preset.is_none() && !lights_something(&s.light) {
            // Waits alone light nothing.
            s.light = ScreenLight::default();
        }
    }

    /// "×" on its own light: the part taken off every list of it, the second text's put aside too.
    pub fn take_off(&mut self, s: &mut Screen, part: KeyPart) {
        let Some(key) = s.key_light() else {
            return;
        };
        let Some(led) = crate::led_steps::part_led(key, part) else {
            return;
        };
        let aside = self.kept.as_mut().and_then(|(_, lines)| lines.as_mut());
        for list in [&mut s.light.lines, &mut s.light.off]
            .into_iter()
            .chain(aside)
        {
            crate::key_lights::drop_led(list, Some(key), led);
        }
        if !lights_something(&s.light) {
            s.light = ScreenLight::default();
        }
    }

    /// "Load preset": its "Press" goes with the second text, its "Press again" with the first; a toggle's ticks the second text where the
    /// input can have one (`again`). With one text, its "Press" only.
    pub fn load_preset(&mut self, s: &mut Screen, preset: &LedPreset, again: bool) {
        if preset.toggle && again && s.again.is_none() {
            s.again = Some(self.kept.take().unwrap_or_default().0);
        }
        let (lines, off) = match s.again {
            Some(_) => (preset.lines.clone(), preset.off.clone()),
            None => (Vec::new(), preset.lines.clone()),
        };
        s.light = ScreenLight {
            lines,
            off,
            preset: Some(PresetLink::of(preset)),
            was_preset: None,
        };
    }

    /// Ctrl + press on `input`: the blue field takes it when it has a screen. Only a press says "no screen": an axis that moves
    /// under the hand is let by.
    pub fn touched(
        &mut self,
        screens: &Screens,
        this: (StackAt, usize),
        input: InputRef,
        action: &mut Action,
    ) {
        if !self.recording || Screen::of(action).is_none() {
            return;
        }
        match screen_at(screens, input) {
            Some(on) => self.pick(screens, this, on, action),
            None if matches!(input.control, Control::Button(_)) => {
                self.refused = Some(Refused::NoScreen);
            }
            None => {}
        }
    }

    /// "+" took `input`, picked in its list or pressed: its light on the part whose list is open.
    pub fn add_light(
        &mut self,
        view: &DeviceView,
        this: (StackAt, usize),
        input: InputRef,
        action: &mut Action,
        out: &mut Vec<crate::model::Command>,
    ) {
        use crate::key_lights::Picked;
        let ActionKind::Screen(s) = &mut action.kind else {
            return;
        };
        let (Some(part), Some(key)) = (self.lights.adding, s.key_light()) else {
            return;
        };
        if self.lights.pick(view, this.0, (key, part), input, out) == Picked::Own {
            (self.lights.adding, self.lights.close) = (None, true);
            let there = own_step(view, s, part, true, false).is_some();
            self.open_light(s, (!there).then_some(part));
            if let Some(light) = &mut self.light {
                light.at = Some((part, s.again.is_some()));
            }
        }
    }

    /// Ctrl + a finger on a strip's part: the blue field takes it.
    pub fn landed(
        &mut self,
        screens: &Screens,
        this: (StackAt, usize),
        on: DeviceScreen,
        action: &mut Action,
    ) {
        let has =
            |d: &crate::model::ScreenDevice| d.id == on.device && d.screens.contains(&on.screen);
        if self.recording && screens.devices.iter().any(has) {
            self.pick(screens, this, on, action);
        }
    }
}

fn lights_something(l: &ScreenLight) -> bool {
    (l.lines.iter().chain(&l.off)).any(|l| !l.targets().is_empty())
}

/// A game's input, or a zone of one: its stack only shows, as the engine's [`sidestick_core::profile::Profile::from_game`].
pub fn from_game(view: &DeviceView, input: InputRef) -> bool {
    input.device.is_game()
        || sidestick_core::profile::zone_of(input)
            .and_then(|z| view.zones.get(z))
            .and_then(|z| z.axis)
            .is_some_and(|a| a.device.is_game())
}

/// Whether it has a light of its own, a missing preset's too.
pub fn has_light(s: &Screen) -> bool {
    let l = &s.light;
    l.preset.is_some() || !l.lines.is_empty() || !l.off.is_empty()
}

/// A light put back (`was`) keeps its preset's name as it is `now`: renamed meanwhile, every link followed.
pub fn keep_name(now: &ScreenLight, was: &mut ScreenLight) {
    if let (Some(now), Some(was)) = (&now.preset, &mut was.preset)
        && now == was
    {
        was.clone_from(now);
    }
}

/// Its texts' lists, in the order they show: the first's, then the second's when it has one.
pub fn lists(s: &Screen) -> impl Iterator<Item = &[LedLine]> {
    let second = s.again.is_some().then_some(s.light.lines.as_slice());
    std::iter::once(s.light.off.as_slice()).chain(second)
}

/// The LED editor's cards, in the order they show: each named after its text, then when it's lit. One text: one card, "Always".
pub fn cards(w: &Words, at: StackAt, s: &Screen) -> Vec<(String, String)> {
    let Some(again) = &s.again else {
        return vec![(w.get("screen.led_always", &[]), String::new())];
    };
    let first = match &s.shows {
        Shows::Text(t) => t.as_str(),
        Shows::Value { .. } => "",
    };
    let second = if again.trim().is_empty() {
        first
    } else {
        again
    };
    let whens = match again_word(at) {
        "screen.while_on" => ["screen.led_while_off", "screen.led_while_on"],
        _ => ["screen.led_first", "screen.led_pressed"],
    };
    let card = |text, when| (quoted(w, s, text), w.get(when, &[]));
    vec![card(first, whens[0]), card(second, whens[1])]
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

/// A text of its, quoted on one line; empty, what shows instead.
fn quoted(w: &Words, s: &Screen, text: &str) -> String {
    match text.trim().is_empty() {
        true if on_strip(s) => w.get("screen.its_bar", &[]),
        true => w.get("screen.its_number", &[]),
        false => {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            w.get("screen.quoted", &[("text", &text)])
        }
    }
}

/// What it shows, in a few words: `"Trim off"`, `"Trim", what the game gets`.
pub fn what(w: &Words, s: &Screen, of: ScreenValue) -> String {
    let words = |t: &str| quoted(w, s, t);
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
pub fn from(w: &Words, view: &DeviceView, from: &Driver, input: InputRef) -> String {
    match (from, crate::game_lines::find(&view.games, input)) {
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

/// The keys that show a number in this mode: a data light has something to light there (EDGE_CASES G32).
pub fn values(screens: &Screens) -> Vec<DeviceLed> {
    (screens.lines.iter())
        .filter(|l| l.screen.shows.is_value())
        .filter_map(|l| l.screen.key_light())
        .collect()
}

/// Another that has this screen in the same mode: the window lets no second one be pointed there (one made by hand or imported: one
/// hides the other for good, G27).
pub fn taken(screens: &Screens, on: DeviceScreen, this: (StackAt, usize)) -> Option<&ScreenLine> {
    others(screens, on, this).find(|l| l.at.mode == this.0.mode)
}

/// What else lights this one's key in this mode, in the profile's order.
pub fn lit(
    screens: &Screens,
    on: DeviceScreen,
    (at, index): (StackAt, usize),
) -> impl Iterator<Item = &KeyLit> {
    (screens.lit.iter()).filter(move |l| l.on == on && (l.at, l.index) != (at, Some(index)))
}

/// Whether a target is a part of the screen's key: "This key" on a Screen.
fn is_led(view: &DeviceView, key: DeviceLed, led: DeviceLed) -> impl Fn(&LedTarget) -> bool {
    move |t| crate::led_steps::leds_of(&view.leds, &t.on_key(Some(key))).contains(&led)
}

/// The color under every light of its key: the modes', else the device's own. None: black.
pub fn under(view: &DeviceView, on: DeviceScreen) -> Option<&LedPaint> {
    let light = on.light()?;
    let canvas = view.leds.iter().find(|c| c.device == light.device)?;
    let spot = canvas.spots.iter().find(|s| s.led == light.led)?;
    spot.mode.as_ref()
}

/// Where the color under the lights is from: "Mode Combat", "The device's own color".
pub fn under_words(w: &Words, view: &DeviceView, paint: &LedPaint) -> String {
    let mode = match &paint.from {
        PaintFrom::AllProfiles => return w.get("screen.under_device", &[]),
        PaintFrom::Mode(m) => Some(m.name.as_str()),
        PaintFrom::Here => (view.modes.iter())
            .find(|m| m.mode.id == view.mode)
            .map(|m| m.mode.name.as_str()),
    };
    let mode = mode.unwrap_or_default();
    w.get("screen.under_mode", &[("mode", mode)])
}

/// Whether its input can have a second text: anything pressed or on, not what has a value.
pub fn has_again(control: Control) -> bool {
    !control.reads_as_axis()
}

/// The second text's box: "Press again" on what's pressed, "While it's on" on a zone or a game's state.
pub fn again_word(at: StackAt) -> &'static str {
    match sidestick_core::profile::zone_of(at.input).is_some() || at.input.device.is_game() {
        true => "screen.while_on",
        false => "device.led_press_again",
    }
}

/// Whether two of those showing on a screen are in one mode.
pub fn two_in_one_mode(screens: &Screens, on: DeviceScreen) -> bool {
    let all = || screens.lines.iter().filter(|l| l.screen.on == Some(on));
    all().any(|l| all().any(|o| o.at.mode == l.at.mode && (o.at, o.index) != (l.at, l.index)))
}

/// What a part of its key ends on while its `second` text shows, or its first. None: no light of its own there, what's under shows.
pub fn light(view: &DeviceView, s: &Screen, second: bool, part: KeyPart) -> Option<LedState> {
    let key: DeviceLed = s.key_light()?;
    let list = if second { &s.light.lines } else { &s.light.off };
    let led = crate::led_steps::part_led(key, part)?;
    crate::led_steps::ends_on(list, is_led(view, key, led)).map(LedState::settled)
}

/// The step of its own light that lights a part, in the list of its `second` text or its first; in that one only when `only`, else in the
/// other one too.
pub fn own_step(
    view: &DeviceView,
    s: &Screen,
    part: KeyPart,
    second: bool,
    only: bool,
) -> Option<(bool, usize)> {
    let key = s.key_light()?;
    let on = is_led(view, key, crate::led_steps::part_led(key, part)?);
    let step = |second: bool| {
        let list = if second { &s.light.lines } else { &s.light.off };
        let i = list.iter().rposition(|l| l.targets().iter().any(&on))?;
        Some((second, i))
    };
    step(second).or_else(|| step(!second).filter(|_| !only))
}

/// The screen's words while its action is edited, its `second` text's or its first's.
pub fn preview(
    screen: &Screen,
    second: bool,
    number: Option<f64>,
    unit: &str,
    limits: Option<(i64, i64)>,
    clicks: u8,
) -> ScreenShow {
    let again = (screen.again.as_deref()).filter(|a| second && !a.trim().is_empty());
    let face = match &screen.shows {
        Shows::Text(t) => Face::Text(
            match (
                again.unwrap_or(t).trim(),
                screen.on.and_then(|on| on.screen.number()),
            ) {
                ("", Some(n)) => n.to_string().into(),
                (t, _) => t.into(),
            },
        ),
        Shows::Value { name, decimals, .. } => {
            let decimals = if limits.is_some() { clicks } else { *decimals };
            let ten = 10i64.pow(u32::from(decimals));
            let number = number.map(|n| (n * ten as f64).round() as i64);
            let now = number.unwrap_or(0);
            Face::Value {
                name: name.trim().into(),
                unit: unit.into(),
                number,
                plus: false,
                decimals,
                widest: limits.map_or((now.min(0), now.max(100 * ten)), |(l, h)| {
                    (l * ten, h * ten)
                }),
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

/// The decimals of the number, so each click shows on an axis moved by steps, as the engine's.
pub fn click_decimals(
    view: &DeviceView,
    input: InputRef,
    where_it_is: bool,
    outputs: &[Action],
) -> u8 {
    use sidestick_core::stepped::{output_decimals, place_decimals, stepped_of, trim_decimals};
    let Some(axis) = stepped_of(input).and_then(|i| view.stepped.get(i)) else {
        return 0;
    };
    let clicks = axis.spec.clicks;
    let place = place_decimals(view.reading.is_some(), clicks);
    if where_it_is {
        return place;
    }
    let output = (outputs.iter().filter(|a| a.enabled))
        .filter_map(|a| match &a.kind {
            ActionKind::Axis { setup, .. } => {
                Some(output_decimals(setup, a.part.is_some(), clicks))
            }
            _ => None,
        })
        .max();
    let trims = (view.trims.iter().filter(|t| t.trim.by == Some(input)))
        .map(|t| trim_decimals(t.trim.max, clicks))
        .max();
    output.or(trims).unwrap_or(place)
}

/// On a knob that trims an axis, with no output of its own: what it adds with the knob at `raw`, and what it can (DESIGN.md "Trim",
/// point 8).
fn trimmed(
    view: &DeviceView,
    knob: InputRef,
    raw: Option<f64>,
    outputs: &[Action],
) -> Option<(Option<f64>, (i64, i64))> {
    let drives = |a: &Action| a.enabled && matches!(a.kind, ActionKind::Axis { .. });
    if outputs.iter().any(drives) {
        return None;
    }
    let mine = || (view.trims.iter().map(|t| &t.trim)).filter(|t| t.by == Some(knob));
    let max = i64::from(mine().map(|t| t.max).max()?);
    let now = raw
        .zip(mine().next_back())
        .map(|(v, t)| t.offset(v) * 100.0);
    Some((now, (-max, max)))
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
    let (now, limits) = (trimmed(view, at.input, raw, outputs).filter(|_| !where_it_is))
        .unwrap_or_else(|| axis_value(raw, where_it_is, view.reading, outputs));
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
            ..Screens::default()
        }
    }

    /// A Screen on another input, in Default.
    fn this() -> (StackAt, usize) {
        (at(input(1, Control::Axis(Axis::Rz))), 0)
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
        state.landed(&screens, this(), other, &mut a);
        assert!(state.recording, "a device out of the profile");
        state.landed(&screens, this(), part(), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(part()));
        assert!(!state.recording);
        state.touched(&screens, this(), input(2, Control::Button(12)), &mut a);
        state.record();
        state.touched(
            &screens,
            this(),
            input(2, Control::Axis(Axis::Slider0)),
            &mut a,
        );
        assert_eq!(Screen::of(&a).unwrap().on, Some(part()));
        state.touched(&screens, this(), input(2, Control::Button(12)), &mut a);
        state.landed(&screens, this(), part(), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)), "not recording");
    }

    #[test]
    fn ctrl_press_fills_the_field_with_a_key_that_has_a_screen() {
        let screens = deck(Vec::new());
        let mut a = Action::new(ActionKind::Screen(text(None, "a")));
        let mut state = ScreenState::open(&a);
        assert!(state.recording, "nothing picked: it waits for a press");
        state.touched(
            &screens,
            this(),
            input(2, Control::Axis(Axis::Slider0)),
            &mut a,
        );
        assert_eq!(state.refused, None, "a strip brushed on the way");
        state.touched(&screens, this(), input(2, Control::Button(3)), &mut a);
        assert_eq!(state.refused, Some(Refused::NoScreen), "a round button");
        assert!(state.recording);
        state.touched(&screens, this(), input(2, Control::Button(12)), &mut a);
        assert_eq!(Screen::of(&a).unwrap().on, Some(key(12)));
        assert!(!state.recording && state.refused.is_none());
        state.touched(&screens, this(), input(2, Control::Button(13)), &mut a);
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
        let this = (at(rz), 0);
        assert_eq!(taken(&screens, key(12), this).unwrap().input, k12);
        assert_eq!(others(&screens, key(12), this).count(), 1);
        assert!(two_in_one_mode(&screens, key(12)));
        screens.lines[0].at.mode = ModeId(1);
        assert!(taken(&screens, key(12), this).is_none(), "another mode");
        assert!(!two_in_one_mode(&screens, key(12)));
    }

    /// One Screen per key and mode: a taken key isn't picked, clicked or pressed; a link says who has it.
    #[test]
    fn a_taken_key_is_refused_and_says_by_whom() {
        let k12 = input(2, Control::Button(12));
        let mut screens = deck(vec![line_of(k12, text(Some(key(12)), "Key"))]);
        let mut a = Action::new(ActionKind::Screen(text(Some(key(9)), "Trim")));
        let mut state = ScreenState::open(&a);
        let on = |a: &Action| Screen::of(a).unwrap().on;
        state.pick(&screens, this(), key(12), &mut a);
        assert_eq!(
            (on(&a), state.refused),
            (Some(key(9)), Some(Refused::Taken(key(12))))
        );
        state.record();
        assert_eq!(state.refused, None);
        state.touched(&screens, this(), k12, &mut a);
        assert_eq!(
            (on(&a), state.refused),
            (Some(key(9)), Some(Refused::Taken(key(12))))
        );
        assert!(state.recording, "another press may fill it");
        // Another mode's isn't in the way.
        screens.lines[0].at.mode = ModeId(1);
        state.pick(&screens, this(), key(12), &mut a);
        assert_eq!(
            (on(&a), state.refused, state.recording),
            (Some(key(12)), None, false)
        );
        // Added on a key another input has: no key, and it says so.
        screens.lines[0] = line_of(
            input(1, Control::Axis(Axis::Rz)),
            text(Some(key(12)), "Trim"),
        );
        let new = Action::new(ActionKind::Screen(text(None, "")));
        let mut state = ScreenState::open(&new);
        state.opened_on_taken(&screens, (at(k12), 0), &new);
        assert_eq!(state.refused, Some(Refused::Taken(key(12))));
        assert!(state.recording);
    }

    /// Ticked, nothing changes: the same words on the same light. Unticked and ticked again, what was there is back. A preset's
    /// "Press" goes with the second text.
    #[test]
    fn the_second_text_starts_as_the_first() {
        let show = |c: &str| LedLine::Show {
            targets: vec![LedTarget::THIS_KEY],
            show: LedState::Solid(c.parse().unwrap()),
        };
        let mut s = text(Some(key(9)), "Lights");
        s.light.off = vec![show("green")];
        let mut state = ScreenState::default();
        state.set_again(&mut s, true, None);
        assert_eq!(s.again.as_deref(), Some(""));
        assert_eq!(s.light.lines, s.light.off);
        let view = DeviceView::default();
        let part = KeyPart::Background;
        assert_eq!(light(&view, &s, true, part), light(&view, &s, false, part));
        assert_eq!(
            preview(&s, true, None, "", None, 0).face,
            Face::Text("Lights".into())
        );
        s.again = Some("On".into());
        s.light.lines = vec![show("red")];
        assert_eq!(
            preview(&s, true, None, "", None, 0).face,
            Face::Text("On".into())
        );
        let was = s.clone();
        state.set_again(&mut s, false, None);
        assert_eq!((&s.again, s.light.lines.len()), (&None, 0));
        assert_eq!(s.light.off, was.light.off);
        state.set_again(&mut s, true, None);
        assert_eq!(s, was);
        let preset = LedPreset {
            id: Default::default(),
            name: "Gear".into(),
            lines: vec![show("yellow")],
            off: Vec::new(),
            toggle: false,
            on_press: false,
        };
        state.set_again(&mut s, false, Some(&preset));
        assert_eq!((s.light.lines.len(), &s.light.off), (0, &preset.lines));
        state.set_again(&mut s, true, Some(&preset));
        assert_eq!((&s.light.lines, s.light.off.len()), (&preset.lines, 0));
    }

    /// "+" on its own input lights the part, on the second text when there is one; Cancel and "×" take it off. A toggle preset ticks the
    /// second text where there can be one, its "Press" on it.
    #[test]
    fn its_led_editor() {
        let show = |c: &str| LedLine::Show {
            targets: vec![LedTarget::THIS_KEY],
            show: LedState::Solid(c.parse().unwrap()),
        };
        let add = Some(KeyPart::Background);
        let mut state = ScreenState::default();
        let mut s = text(Some(key(9)), "Lights\noff");
        state.open_light(&mut s, add);
        assert_eq!(
            (s.light.lines.len(), &s.light.off),
            (0, &vec![show("green")])
        );
        state.close_light(&mut s, true);
        assert!(!has_light(&s) && state.light.is_none());
        s.again = Some("Lights\non".into());
        state.open_light(&mut s, add);
        assert_eq!(
            (&s.light.lines, s.light.off.len()),
            (&vec![show("green")], 0)
        );
        state.close_light(&mut s, false);
        assert!(has_light(&s));
        // A part more is a line more; taken off, the other stays, and its step is found.
        state.open_light(&mut s, Some(KeyPart::Ring));
        state.close_light(&mut s, false);
        assert_eq!(s.light.lines.len(), 2);
        let view = DeviceView::default();
        let step = |s: &Screen, part, second, only| own_step(&view, s, part, second, only);
        assert_eq!(step(&s, KeyPart::Ring, false, false), Some((true, 1)));
        assert_eq!(step(&s, KeyPart::Ring, false, true), None);
        state.take_off(&mut s, KeyPart::Ring);
        assert_eq!(s.light.lines, [show("green")]);
        // Taken off with the second text put aside: it doesn't come back with it.
        state.set_again(&mut s, false, None);
        state.take_off(&mut s, KeyPart::Background);
        state.set_again(&mut s, true, None);
        assert_eq!(
            (s.again.as_deref(), has_light(&s)),
            (Some("Lights\non"), false)
        );
        // A light made while the second text was aside: it starts there too.
        state.set_again(&mut s, false, None);
        s.light.off = vec![show("red")];
        state.set_again(&mut s, true, None);
        assert_eq!(s.light.lines, s.light.off);
        // Waits alone light nothing.
        state.open_light(&mut s, None);
        (s.light.lines, s.light.off) = (vec![LedLine::Wait(None)], Vec::new());
        state.close_light(&mut s, false);
        assert!(!has_light(&s));

        let gear = LedPreset {
            id: sidestick_core::preset_store::new_id(),
            name: "Gear".into(),
            lines: vec![show("red")],
            off: vec![show("green")],
            toggle: true,
            on_press: false,
        };
        let mut s = text(Some(key(9)), "Gear");
        let was = s.clone();
        state.open_light(&mut s, None);
        state.load_preset(&mut s, &gear, true);
        assert_eq!(s.again.as_deref(), Some(""));
        assert_eq!((&s.light.lines, &s.light.off), (&gear.lines, &gear.off));
        assert!(s.light.preset.as_ref().is_some_and(|l| l.is(&gear)));
        // "+" on a preset's light adds nothing and says so.
        let mut linked = s.clone();
        let mut other = ScreenState::default();
        other.open_light(&mut linked, add);
        assert_eq!(linked, s);
        assert!(other.light.as_ref().is_some_and(|l| l.preset));
        state.close_light(&mut s, true);
        assert_eq!(s, was);
        // A value has no second text: its "Press" only.
        state.load_preset(&mut s, &gear, false);
        assert_eq!((&s.again, s.light.lines.len()), (&None, 0));
        assert_eq!(s.light.off, gear.lines);
    }

    #[test]
    fn its_led_editors_cards_are_its_texts() {
        let w = Words::english();
        let mut s = text(Some(key(9)), "Lights\noff");
        let button = at(input(2, Control::Button(9)));
        let names = |s: &Screen, at| {
            cards(&w, at, s)
                .into_iter()
                .map(|c| c.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&s, button), ["Always"]);
        s.again = Some(String::new());
        assert_eq!(names(&s, button), ["\"Lights off\"", "\"Lights off\""]);
        s.again = Some("Lights\non".into());
        assert_eq!(names(&s, button), ["\"Lights off\"", "\"Lights on\""]);
        assert_eq!(cards(&w, button, &s)[1].1, "after a press");
        let state = at(InputRef {
            device: DeviceId::game("msfs"),
            control: Control::Button(1),
        });
        assert_eq!(cards(&w, state, &s)[1].1, "while it's on");
    }

    #[test]
    fn the_preview_has_its_light_and_the_curves_value() {
        let blue: Color = "medium blue".parse().unwrap();
        let rz = input(1, Control::Axis(Axis::Rz));
        let mut value = Screen::new(rz, Some(key(12)));
        let view = DeviceView::default();
        let part = KeyPart::Background;
        assert_eq!(light(&view, &value, false, part), None);
        value.light.off = vec![LedLine::Show {
            targets: vec![LedTarget::THIS_KEY],
            show: LedState::Solid(blue),
        }];
        let on = Some(LedState::Solid(blue));
        assert_eq!(light(&view, &value, false, part), on);
        assert_eq!(light(&view, &value, false, KeyPart::Ring), None);
        let shown = preview(&value, false, Some(-12.4), "%", Some((-100, 100)), 0);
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
        // On a knob that trims an axis: what it adds, sized for its maximum; one with an output of its own, that output.
        let target = sidestick_core::output::VJoyAxis {
            device: sidestick_core::output::VJoyId(1),
            axis: sidestick_core::input::Axis::X,
        };
        let knob = InputRef {
            device: DeviceId(uuid::Uuid::from_u128(7)),
            control: Control::Axis(sidestick_core::input::Axis::Z),
        };
        let mut trim = sidestick_core::trim::Trim::new(target.into());
        (trim.by, trim.max) = (Some(knob), 30);
        let line = crate::model::MovedLine {
            kind: sidestick_core::modifier::ModifierKind::Trim,
            place: crate::model::UseLine {
                profile: None,
                device: String::new(),
                input: crate::model::UseInput::Control(knob.control),
                mode: None,
            },
            target: crate::model::Target::VJoyAxis(target),
            mode: Default::default(),
            at: knob,
        };
        let view = DeviceView {
            trims: vec![crate::model::TrimLine {
                trim,
                axes: Vec::new(),
                line,
            }],
            ..DeviceView::default()
        };
        let at = StackAt {
            mode: Default::default(),
            input: knob,
            block: 0,
        };
        let live = LiveInputs::default();
        let own = Action::new(ActionKind::Axis {
            setup: Default::default(),
            target: target.into(),
        });
        let reads = |here, outputs: &[Action]| {
            let (n, _, limits) = value_now(&view, &live, at, Some(0.4), here, outputs);
            (n.map(f64::round), limits)
        };
        assert_eq!(reads(false, &[]), (Some(12.0), Some((-30, 30))));
        assert_eq!(reads(true, &[]), (Some(40.0), Some((-100, 100))));
        assert_eq!(reads(false, &[own]), (Some(40.0), Some((-100, 100))));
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
