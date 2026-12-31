//! The stack's LED action editor, its pure parts (DESIGN.md "The LED canvas", point 16; sketch
//! `docs/gui/led-action-editor.html`): what a line shows in the picker's words, the steps list's moves, the card's
//! swatches, the targets as the profile reads them on the canvases, what "Show on the device" covers, and a preset's
//! own undo while it's edited for every button. Tested anywhere.

use std::time::Duration;

use sidestick_core::input::{Control, DeviceId, InputRef};
use sidestick_core::led::{Color, DeviceLed, KeyPart, LedId, LedState, LoupedeckLed};
use sidestick_core::led_preset::LedPreset;
use sidestick_core::preset_store::PresetId;
use sidestick_core::profile::{ItemId, LedLine, LedTarget};
use sidestick_core::times::{Period, Times};

use crate::i18n::Words;
use crate::model::{Command, LedCanvas, LedCover, LedGroupLine};
use crate::preset_undo::Undo;

/// "Show on the device": the last look stays this long after the list's last change, then the LEDs go back.
pub const SHOW_LAST: Duration = Duration::from_secs(3);
/// What a new line shows.
pub const NEW_COLOR: Color = Color::rgb(0, 255, 0);

/// How a line blinks, as the editor offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blink {
    No,
    Slow,
    Fast,
}

/// A line's look in the picker's terms: its color and blink; None for one the picker can't say (written by hand: a
/// sequence, another blink length, a blink's own second color). A color picked replaces it (as point 15).
pub fn look(show: &LedState) -> Option<(Color, Blink)> {
    match show {
        LedState::Solid(c) => Some((*c, Blink::No)),
        LedState::Blink {
            color,
            period,
            between: None,
        } => match period {
            Period::Slow => Some((*color, Blink::Slow)),
            Period::Fast => Some((*color, Blink::Fast)),
            Period::Own(_) => None,
        },
        _ => None,
    }
}

/// The picker's words for a blink, its length as this PC's default times have it: "Slow 1 s".
pub fn blink_words(w: &Words, blink: Blink, times: &Times) -> String {
    let (key, period) = match blink {
        Blink::No => return w.get("leds_action.solid", &[]),
        Blink::Slow => ("leds_action.slow", Period::Slow),
        Blink::Fast => ("leds_action.fast", Period::Fast),
    };
    let secs = crate::describe::number(w, period.length(times).as_secs_f64());
    w.get(key, &[("secs", &secs)])
}

/// A look in words: "red", "blink red · fast", or "custom" for one written by hand.
pub fn look_words(w: &Words, show: &LedState) -> String {
    match look(show) {
        Some((c, Blink::No)) => crate::led_canvas::color_name(w, c),
        Some((c, Blink::Slow)) => w.get(
            "leds_action.blink_slow",
            &[("color", &crate::led_canvas::color_name(w, c))],
        ),
        Some((c, Blink::Fast)) => w.get(
            "leds_action.blink_fast",
            &[("color", &crate::led_canvas::color_name(w, c))],
        ),
        None => w.get(
            "leds_action.custom",
            &[(
                "color",
                &crate::led_canvas::color_name(w, first_color(show)),
            )],
        ),
    }
}

/// A look from the picker: a blink's dark half shows what's under (no color of its own).
pub fn with_look(color: Color, blink: Blink) -> LedState {
    let period = match blink {
        Blink::No => return LedState::Solid(color),
        Blink::Slow => Period::Slow,
        Blink::Fast => Period::Fast,
    };
    LedState::Blink {
        color,
        period,
        between: None,
    }
}

/// The color a look shows first (a custom one's too): the swatch, the line's dot.
pub fn first_color(show: &LedState) -> Color {
    crate::led_canvas::shown(show).0
}

/// A step dragged from `from` to `to`'s place (the list's drag and its Move up / Move down).
pub fn move_step<T>(list: &mut Vec<T>, from: usize, to: usize) {
    if from >= list.len() || to >= list.len() || from == to {
        return;
    }
    let step = list.remove(from);
    list.insert(to, step);
}

/// "+ Step → LEDs": a new line, on the targets of the list's last line (else `fallback`'s), green. None when there's
/// no target at all to start from: a line never has none (the profile refuses it).
pub fn new_show(
    list: &[LedLine],
    fallback: &[LedLine],
    first: Option<LedTarget>,
) -> Option<LedLine> {
    let last = |l: &[LedLine]| {
        l.iter()
            .rev()
            .find(|l| !l.targets().is_empty())
            .map(|l| l.targets().to_vec())
    };
    let targets = last(list)
        .or_else(|| last(fallback))
        .or_else(|| first.map(|t| vec![t]))?;
    Some(LedLine::Show {
        targets,
        show: LedState::Solid(NEW_COLOR),
    })
}

/// A list's swatch on the stack's card: its last line's look (its LEDs end on it); None when it shows nothing.
pub fn swatch(list: &[LedLine]) -> Option<&LedState> {
    list.iter().rev().find_map(|l| match l {
        LedLine::Show { show, .. } => Some(show),
        LedLine::Wait(..) => None,
    })
}

/// What one LED ends on with a list played to its end: its last look after the last wait, its own line before its group's (the engine's
/// plan, `eval::led_plan`). None: what's under. `on`: whether a target is that LED or has it.
pub fn ends_on(list: &[LedLine], on: impl Fn(&LedTarget) -> bool) -> Option<&LedState> {
    let own = (list.iter().flat_map(LedLine::targets)).any(|t| !t.is_group() && on(t));
    let last_wait = list.iter().rposition(|l| matches!(l, LedLine::Wait(..)));
    let after = &list[last_wait.map_or(0, |i| i + 1)..];
    after.iter().rev().find_map(|l| match l {
        LedLine::Show { targets, show } => (targets.iter())
            .any(|t| on(t) && !(own && t.is_group()))
            .then_some(show),
        LedLine::Wait(..) => None,
    })
}

/// A target picked on the small canvas (its chip): in or out of the line; the last one stays (a line names one at
/// least). Returns whether it changed.
pub fn flip_target(targets: &mut Vec<LedTarget>, t: LedTarget) -> bool {
    match targets.iter().position(|x| *x == t) {
        Some(_) if targets.len() == 1 => false,
        Some(i) => {
            targets.remove(i);
            true
        }
        // "All LEDs" (point 17) is everything: picked, it replaces the line's targets; anything picked beside it
        // replaces it (it's in it already: a long line for nothing).
        None if t == LedTarget::All => {
            *targets = vec![t];
            true
        }
        None => {
            targets.retain(|x| *x != LedTarget::All);
            targets.push(t);
            true
        }
    }
}

/// A canvas's groups as the profile reads them: its own copy if it has one, else the device's.
pub fn groups(c: &LedCanvas) -> &[LedGroupLine] {
    c.copy.as_deref().unwrap_or(&c.groups)
}

/// The group an LED is in, as the profile reads them.
pub fn group_of(c: &LedCanvas, led: sidestick_core::led::LedId) -> Option<ItemId> {
    let spot = c.spots.iter().find(|s| s.led == led)?;
    if c.copy.is_some() {
        spot.copy_group
    } else {
        spot.group
    }
}

/// A target's LEDs, as the profile reads its groups (a group nobody has: none, as G16 says).
pub fn leds_of(canvases: &[LedCanvas], t: &LedTarget) -> Vec<DeviceLed> {
    match *t {
        LedTarget::Led(l) => vec![l],
        LedTarget::Group { device, id } => canvases
            .iter()
            .filter(|c| c.device == device)
            .flat_map(|c| {
                c.spots
                    .iter()
                    .filter(move |s| group_of(c, s.led) == Some(id))
                    .map(move |s| DeviceLed { device, led: s.led })
            })
            .collect(),
        // Every placed LED of every device set up (point 17).
        LedTarget::All => canvases
            .iter()
            .filter(|c| c.setup_done && !c.no_leds)
            .flat_map(|c| {
                (c.spots.iter().filter(|s| s.at.is_some())).map(|s| DeviceLed {
                    device: c.device,
                    led: s.led,
                })
            })
            .collect(),
        // Its Screen's to know ([`LedTarget::on_key`]).
        LedTarget::ThisKey(_) => Vec::new(),
    }
}

/// A list as a Screen plays it, "This key" the LED it is (`key`: the light of the key it shows on).
pub fn on_key(list: &[LedLine], key: Option<DeviceLed>) -> Vec<LedLine> {
    let mut list = list.to_vec();
    for line in &mut list {
        if let LedLine::Show { targets, .. } = line {
            for t in targets {
                *t = t.on_key(key);
            }
        }
    }
    list
}

/// "This key" or a part of it, in the GUI's words: their key.
pub fn this_key_word(part: KeyPart) -> &'static str {
    match part {
        KeyPart::Background => "leds_action.this_key",
        KeyPart::Data => "leds_action.this_key_data",
        KeyPart::Ring => "leds_action.this_key_ring",
    }
}

/// A key's part in words, by the key's name: "Gear: data"; the key itself, its name alone.
pub fn part_name(w: &Words, name: &str, part: KeyPart) -> String {
    let key = match part {
        KeyPart::Background => return name.to_string(),
        KeyPart::Data => "leds_action.part_data",
        KeyPart::Ring => "leds_action.part_ring",
    };
    w.get(key, &[("name", name)])
}

/// An LED in words, a key's part by its key: its name on the canvas, else its button's where we know it (a Loupedeck's: "Button 9"), else
/// its address.
pub fn led_name(w: &Words, name: Option<&str>, led: LedId) -> String {
    let (key, part) = led.key_and_part();
    let name = match (name, key) {
        (Some(name), _) => name.to_string(),
        (None, LedId::Loupedeck(l)) => crate::describe::input(w, Control::Button(l.button())),
        (None, _) => key.to_string(),
    };
    part_name(w, &name, part)
}

/// A part's name and what it is, in the GUI's words: their keys.
pub fn part_words(part: KeyPart) -> [&'static str; 2] {
    match part {
        KeyPart::Background => [
            "leds_action.part.background",
            "leds_action.part_hint.background",
        ],
        KeyPart::Data => ["leds_action.part.data", "leds_action.part_hint.data"],
        KeyPart::Ring => ["leds_action.part.ring", "leds_action.part_hint.ring"],
    }
}

/// The part `part` of a light, as its address. None: it has no such part (a round button's ring).
pub fn part_led(light: DeviceLed, part: KeyPart) -> Option<DeviceLed> {
    light.led.part(part).map(|led| DeviceLed { led, ..light })
}

/// What a click on `led`, or on its part `part`, picks on the small canvas: "This key" on the Screen's own key (it follows "Show on"),
/// unless the line names that LED itself. None: it has no such part.
pub fn spot_target(
    targets: &[LedTarget],
    led: DeviceLed,
    part: KeyPart,
    this_key: Option<DeviceLed>,
) -> Option<LedTarget> {
    let itself = LedTarget::Led(part_led(led, part)?);
    Some(match this_key == Some(led) && !targets.contains(&itself) {
        true => LedTarget::ThisKey(part),
        false => itself,
    })
}

/// The parts a line picks of the key `led`.
pub fn picked_parts(
    targets: &[LedTarget],
    led: DeviceLed,
    this_key: Option<DeviceLed>,
) -> Vec<KeyPart> {
    (KeyPart::ALL.into_iter())
        .filter(|&p| spot_target(targets, led, p, this_key).is_some_and(|t| targets.contains(&t)))
        .collect()
}

/// The parts "This key" offers in a line: those its light has, and one it lacks that the line names, to be taken off.
pub fn this_key_parts(targets: &[LedTarget], this_key: Option<DeviceLed>) -> Vec<KeyPart> {
    let has = |p| this_key.is_some_and(|l| part_led(l, p).is_some());
    (KeyPart::ALL.into_iter())
        .filter(|&p| has(p) || targets.contains(&LedTarget::ThisKey(p)))
        .collect()
}

/// Whether a target is a key's data where that key shows no number (EDGE_CASES G32). `values`: the keys that show one.
pub fn no_data(t: &LedTarget, this_key: Option<DeviceLed>, values: &[DeviceLed]) -> bool {
    let LedTarget::Led(l) = t.on_key(this_key) else {
        return false;
    };
    let (led, part) = l.led.key_and_part();
    part == KeyPart::Data && !values.contains(&DeviceLed { led, ..l })
}

/// The input's own light, "This key" in its LED action (the engine's `Profile::own_light`): a Loupedeck's button's, on its canvas.
pub fn own_light(canvases: &[LedCanvas], input: InputRef) -> Option<DeviceLed> {
    let Control::Button(n) = input.control else {
        return None;
    };
    let led = LedId::Loupedeck(LoupedeckLed::of_button(n)?);
    let canvas = canvases.iter().find(|c| c.device == input.device)?;
    (canvas.spots.iter())
        .any(|s| s.led == led)
        .then_some(DeviceLed {
            device: input.device,
            led,
        })
}

/// A target in words: an LED as [`led_name`] says it, a group by its name; with the
/// device's label when it isn't `here` (the input's device). None for a group gone (G16).
pub fn target_name(
    w: &Words,
    canvases: &[LedCanvas],
    t: &LedTarget,
    here: Option<DeviceId>,
) -> Option<String> {
    let c = canvases.iter().find(|c| Some(c.device) == t.device());
    let name = match *t {
        LedTarget::Led(l) => {
            let key = l.led.key_and_part().0;
            let spot = c.and_then(|c| c.spots.iter().find(|s| s.led == key));
            led_name(w, spot.and_then(|s| s.name.as_deref()), l.led)
        }
        LedTarget::Group { id, .. } => groups(c?).iter().find(|g| g.id == id)?.name.clone(),
        LedTarget::All => w.get("leds_action.all_leds", &[]),
        LedTarget::ThisKey(_) => return None,
    };
    Some(match c {
        Some(c) if Some(c.device) != here => format!("{} › {name}", c.label),
        _ => name,
    })
}

/// Whether a profile's LED action may target a device: one in the profile only (the engine drives no other); an app
/// signal's editor (`signal`) offers every device (a signal is the PC's, lit on the running profile's).
pub fn offered(c: &LedCanvas, signal: bool) -> bool {
    signal || c.member
}

/// A line's devices with their LED setup done, in its targets' order, once each: the picker keeps them all, a device
/// that left the profile too, so its targets can be taken off.
pub fn line_devices(canvases: &[LedCanvas], targets: &[LedTarget]) -> Vec<DeviceId> {
    let mut out: Vec<DeviceId> = Vec::new();
    for d in targets.iter().filter_map(LedTarget::device) {
        if !out.contains(&d) && canvases.iter().any(|c| c.device == d && c.setup_done) {
            out.push(d);
        }
    }
    out
}

/// The device the target picker opens on: the input's, when it has an LED setup, else the first that has one; for a
/// profile's LED action, among the profile's devices only ([`offered`]).
pub fn picker_device(canvases: &[LedCanvas], input: DeviceId, signal: bool) -> Option<DeviceId> {
    let ready = |c: &&LedCanvas| c.setup_done && !c.no_leds && offered(c, signal);
    canvases
        .iter()
        .find(|c| c.device == input && ready(c))
        .or_else(|| canvases.iter().find(ready))
        .map(|c| c.device)
}

/// A new LED action's first target ("+ Add → LED"): the input's device's first placed LED, else the first placed LED
/// of a device set up (in the profile, unless `signal`). None: no such device (the menu says so).
pub fn first_target(canvases: &[LedCanvas], input: DeviceId, signal: bool) -> Option<LedTarget> {
    let device = picker_device(canvases, input, signal)?;
    let c = canvases.iter().find(|c| c.device == device)?;
    let spot = c
        .spots
        .iter()
        .filter(|s| s.at.is_some())
        .min_by_key(|s| s.at.map(|(x, y)| (y, x)))
        .or_else(|| c.spots.first())?;
    Some(LedTarget::Led(DeviceLed {
        device,
        led: spot.led,
    }))
}

/// "Show on the device": one list on its LEDs (through the canvas's cover), and how long until the LEDs go back (the
/// list's last change, then [`SHOW_LAST`]).
pub fn show_cover(list: &[LedLine], canvases: &[LedCanvas]) -> (LedCover, Duration) {
    cover(list, canvases, true)
}

/// [`show_cover`]; `lines_end`: every line ends with the wait after it (an LED action), or not (an app signal).
fn cover(list: &[LedLine], canvases: &[LedCanvas], lines_end: bool) -> (LedCover, Duration) {
    let times = crate::default_times::now();
    let list: Vec<LedLine> = list.iter().map(|l| l.timed(&times)).collect();
    let (shows, last) =
        sidestick_core::eval::led_preview(&list, &|t: &LedTarget| leds_of(canvases, t), lines_end);
    (
        LedCover {
            leds: shows.into_iter().collect(),
        },
        last + SHOW_LAST,
    )
}

/// "Show on the device" for an app signal (point 17): as [`show_cover`], its lines not ended by their waits.
pub fn show_signal_cover(list: &[LedLine], canvases: &[LedCanvas]) -> (LedCover, Duration) {
    cover(list, canvases, false)
}

/// An LED preset edited for every button using it ("Edit for all N buttons"), with the editor's own undo
/// ([`crate::preset_undo`]): its changes are undone in the editor until it closes. Its steps compare without the
/// name (a rename is its own command).
#[derive(Debug, Clone, PartialEq)]
pub struct PresetEdit {
    pub name: String,
    id: PresetId,
    undo: Undo<LedPreset>,
}

impl PresetEdit {
    pub fn start(preset: LedPreset) -> Self {
        Self {
            name: preset.name.clone(),
            id: preset.id,
            undo: Undo::start(body(&preset)),
        }
    }

    fn command(&self, body: LedPreset) -> Command {
        Command::EditLedPreset {
            preset: LedPreset {
                name: self.name.clone(),
                id: self.id,
                ..body
            },
        }
    }

    /// The lists and toggle as they are now, once the mouse is up: a change goes out, its step back what the
    /// preset's file holds (`file`, from the view).
    pub fn changed(&mut self, now: &LedPreset, file: Option<&LedPreset>) -> Option<Command> {
        let body = self.undo.changed(&body(now), file.map(body).as_ref())?;
        Some(self.command(body))
    }

    /// Ctrl+Z: the step back, put in `now` and sent.
    pub fn undo(&mut self, now: &mut LedPreset) -> Option<Command> {
        let body = self.undo.undo(&mut self::body(now))?;
        put(now, &body);
        Some(self.command(body))
    }

    pub fn redo(&mut self, now: &mut LedPreset) -> Option<Command> {
        let body = self.undo.redo(&mut self::body(now))?;
        put(now, &body);
        Some(self.command(body))
    }

    /// Cancel: back to how it was when its editing began, sent if anything changed.
    pub fn back_to_start(&mut self) -> Option<Command> {
        let body = self.undo.back_to_start()?;
        Some(self.command(body))
    }
}

/// A preset's lists and toggle, its name and ID aside: what its undo compares.
fn body(p: &LedPreset) -> LedPreset {
    LedPreset {
        id: PresetId::nil(),
        name: String::new(),
        ..p.clone()
    }
}

/// A step's lists and toggle into `now`, its name kept.
fn put(now: &mut LedPreset, body: &LedPreset) {
    *now = LedPreset {
        id: now.id,
        name: std::mem::take(&mut now.name),
        ..body.clone()
    };
}

/// What links an LED preset, in words: "2 buttons, 1 light", "3 buttons", "1 light" (DESIGN.md "A condition's light":
/// "used by" counts lights).
pub fn holders(w: &crate::i18n::Words, buttons: usize, lights: usize) -> String {
    let b = w.count("leds_action.buttons", buttons, &[]);
    let l = w.count("leds_action.lights", lights, &[]);
    match (buttons, lights) {
        (_, 0) => b,
        (0, _) => l,
        _ => format!("{b}, {l}"),
    }
}

/// "used by 2 buttons, 1 light" (no light: the buttons' words as before).
pub fn used_by(w: &crate::i18n::Words, buttons: usize, lights: usize) -> String {
    if lights == 0 {
        return w.count("leds_action.used_by", buttons, &[]);
    }
    w.get(
        "leds_action.used_by_mixed",
        &[("what", &holders(w, buttons, lights))],
    )
}

/// "Edit for all 2 buttons, 1 light"; "Edit the preset" when only one thing links it.
pub fn edit_for_all(w: &crate::i18n::Words, buttons: usize, lights: usize) -> String {
    if lights == 0 || buttons + lights == 1 {
        return w.count("leds_action.edit_preset", buttons + lights, &[]);
    }
    w.get(
        "leds_action.edit_preset_mixed",
        &[("what", &holders(w, buttons, lights))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LedSpot;

    #[test]
    fn used_by_counts_lights_beside_buttons() {
        let w = crate::i18n::Words::english();
        assert_eq!(used_by(&w, 2, 0), "used by 2 buttons");
        assert_eq!(used_by(&w, 2, 1), "used by 2 buttons, 1 light");
        assert_eq!(used_by(&w, 0, 3), "used by 3 lights");
        assert_eq!(edit_for_all(&w, 0, 1), "Edit the preset");
        assert_eq!(edit_for_all(&w, 3, 0), "Edit for all 3 buttons");
        assert_eq!(edit_for_all(&w, 1, 1), "Edit for all 1 button, 1 light");
        assert_eq!(holders(&w, 0, 2), "2 lights");
    }

    fn dev() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(2))
    }

    fn led(n: u8) -> DeviceLed {
        DeviceLed {
            device: dev(),
            led: format!("onboard:{n}").parse().unwrap(),
        }
    }

    fn spot(n: u8, at: Option<(i32, i32)>, group: Option<ItemId>) -> LedSpot {
        LedSpot {
            led: led(n).led,
            name: (n == 1).then(|| "Gear".to_string()),
            at,
            group,
            copy_group: None,
            mode: None,
            base: None,
            used_by: None,
        }
    }

    fn canvas() -> LedCanvas {
        LedCanvas {
            device: dev(),
            label: "Throttle".into(),
            color: sidestick_core::profile::MODE_PALETTE[0],
            spots: vec![
                spot(3, Some((4, 0)), Some(ItemId(1))),
                spot(1, Some((1, 2)), None),
                spot(2, Some((0, 0)), Some(ItemId(1))),
                spot(4, None, None),
            ],
            groups: vec![LedGroupLine {
                id: ItemId(1),
                name: "Weapons".into(),
                uses: Default::default(),
                here: None,
                base: None,
                presets: Vec::new(),
                signals: Vec::new(),
            }],
            copy: None,
            copy_only: Vec::new(),
            no_leds: false,
            setup_done: true,
            fixed: false,
            member: true,
        }
    }

    /// After the last wait, own before group; a look its wait ended leaves what's under.
    #[test]
    fn what_an_led_ends_on() {
        let group = LedTarget::Group {
            device: dev(),
            id: ItemId(1),
        };
        let line = |t: LedTarget, c: Color| LedLine::Show {
            targets: vec![t],
            show: LedState::Solid(c),
        };
        let (red, green) = (Color::rgb(255, 0, 0), Color::rgb(0, 255, 0));
        let own = LedTarget::Led(led(3));
        let on = |t: &LedTarget| leds_of(&[canvas()], t).contains(&led(3));
        let end = |l: &[LedLine]| ends_on(l, on).cloned();
        let wait = || LedLine::Wait(None);
        assert_eq!(
            end(&[line(own, red), wait(), line(own, green)]),
            Some(LedState::Solid(green))
        );
        assert_eq!(end(&[line(own, red), wait()]), None);
        assert_eq!(
            end(&[line(own, red), line(group, green)]),
            Some(LedState::Solid(red))
        );
        assert_eq!(end(&[line(group, green)]), Some(LedState::Solid(green)));
        assert_eq!(end(&[line(LedTarget::Led(led(1)), red)]), None);
    }

    /// A mode's layer keeps a device that left the profile while the layer colors one of its LEDs or groups: a color from a
    /// mode under it or the device's own doesn't count.
    #[test]
    fn a_canvas_is_painted_here_by_this_layer_only() {
        use crate::model::{LedPaint, PaintFrom};
        let paint = |from| LedPaint {
            show: LedState::Solid(Color::rgb(0, 255, 0)),
            from,
            group: None,
        };
        let mut c = canvas();
        assert!(!c.painted_here());
        c.spots[1].mode = Some(paint(PaintFrom::AllProfiles));
        assert!(!c.painted_here());
        c.spots[1].mode = Some(paint(PaintFrom::Here));
        assert!(c.painted_here());
        let mut g = canvas();
        g.groups[0].here = Some(LedState::Solid(Color::rgb(0, 0, 255)));
        assert!(g.painted_here(), "a group colored here");
    }

    #[test]
    fn the_picker_says_what_it_can_and_a_blink_has_no_second_color() {
        let red = Color::rgb(255, 0, 0);
        for blink in [Blink::No, Blink::Slow, Blink::Fast] {
            assert_eq!(look(&with_look(red, blink)), Some((red, blink)));
        }
        let odd = LedState::Blink {
            color: red,
            period: Period::Own(Duration::from_millis(700)),
            between: None,
        };
        assert_eq!(look(&odd), None, "written by hand: custom");
        assert_eq!(first_color(&odd), red);
    }

    #[test]
    fn a_blink_says_how_long_it_is_on_this_pc() {
        use sidestick_core::times::TimeOf;
        let (en, fr) = (Words::english(), Words::french());
        let mut times = Times::default();
        assert_eq!(blink_words(&en, Blink::No, &times), "Solid");
        assert_eq!(blink_words(&en, Blink::Slow, &times), "Slow 1 s");
        assert_eq!(blink_words(&fr, Blink::Fast, &times), "Rapide 0,4 s");
        times.set(TimeOf::SlowBlink, Duration::from_millis(2500));
        assert_eq!(blink_words(&en, Blink::Slow, &times), "Slow 2.5 s");
    }

    #[test]
    fn steps_move_and_a_new_line_takes_the_last_targets() {
        let mut list = vec![1, 2, 3];
        move_step(&mut list, 0, 2);
        assert_eq!(list, [2, 3, 1]);
        move_step(&mut list, 2, 0);
        assert_eq!(list, [1, 2, 3]);
        move_step(&mut list, 0, 9);
        assert_eq!(list, [1, 2, 3], "out of the list: nothing");
        let gear = LedTarget::Led(led(1));
        let first = [LedLine::Show {
            targets: vec![gear],
            show: LedState::Solid(Color::OFF),
        }];
        let new = new_show(&[LedLine::Wait(None)], &first, None).unwrap();
        assert_eq!(new.targets(), [gear], "from the other list");
        assert_eq!(
            new_show(&[], &[], None),
            None,
            "never a line with no target"
        );
        assert_eq!(swatch(&first), Some(&LedState::Solid(Color::OFF)));
        assert_eq!(swatch(&[LedLine::Wait(None)]), None);
    }

    #[test]
    fn a_line_keeps_one_target_at_least() {
        let (a, b) = (LedTarget::Led(led(1)), LedTarget::Led(led(2)));
        let mut t = vec![a];
        assert!(!flip_target(&mut t, a));
        assert!(flip_target(&mut t, b));
        assert!(flip_target(&mut t, a));
        assert_eq!(t, [b]);
    }

    #[test]
    fn all_leds_replaces_the_targets_and_is_replaced() {
        let (a, b) = (LedTarget::Led(led(1)), LedTarget::Led(led(2)));
        let mut t = vec![a, b];
        assert!(flip_target(&mut t, LedTarget::All));
        assert_eq!(t, [LedTarget::All]);
        // The last one stays.
        assert!(!flip_target(&mut t, LedTarget::All));
        assert!(flip_target(&mut t, a));
        assert_eq!(t, [a]);
    }

    #[test]
    fn targets_read_through_the_canvases() {
        let c = [canvas()];
        let weapons = LedTarget::Group {
            device: dev(),
            id: ItemId(1),
        };
        assert_eq!(leds_of(&c, &weapons), [led(3), led(2)]);
        let w = Words::english();
        assert_eq!(
            target_name(&w, &c, &weapons, Some(dev())).as_deref(),
            Some("Weapons")
        );
        assert_eq!(
            target_name(&w, &c, &LedTarget::Led(led(1)), None).as_deref(),
            Some("Throttle › Gear")
        );
        let gone = LedTarget::Group {
            device: dev(),
            id: ItemId(9),
        };
        assert_eq!(target_name(&w, &c, &gone, None), None);
        // The top-left placed LED of the input's device.
        assert_eq!(first_target(&c, dev(), false), Some(LedTarget::Led(led(2))));
        let mut not_set_up = canvas();
        not_set_up.setup_done = false;
        assert_eq!(first_target(&[not_set_up], dev(), false), None);
        // A device not in the profile: never a profile's LED action's, still an app signal's.
        let mut out = canvas();
        out.member = false;
        assert_eq!(first_target(std::slice::from_ref(&out), dev(), false), None);
        assert_eq!(
            picker_device(std::slice::from_ref(&out), dev(), false),
            None
        );
        assert_eq!(
            first_target(&[out], dev(), true),
            Some(LedTarget::Led(led(2)))
        );
        // A line's devices, each once, in its order; one with no LED setup left out.
        let other = DeviceId(uuid::Uuid::from_u128(9));
        let mut second = canvas();
        second.device = other;
        second.member = false;
        let mut bare = canvas();
        bare.device = DeviceId(uuid::Uuid::from_u128(7));
        bare.setup_done = false;
        let on = |d: DeviceId| {
            LedTarget::Led(DeviceLed {
                device: d,
                ..led(1)
            })
        };
        let targets = [on(other), on(bare.device), on(dev()), on(other)];
        assert_eq!(
            line_devices(&[canvas(), second, bare], &targets),
            [other, dev()]
        );
    }

    #[test]
    fn show_on_the_device_covers_the_list_then_gives_the_leds_back() {
        let c = [canvas()];
        let list = [
            LedLine::Show {
                targets: vec![LedTarget::Group {
                    device: dev(),
                    id: ItemId(1),
                }],
                show: LedState::Solid(Color::rgb(255, 0, 0)),
            },
            LedLine::Wait(Some(Duration::from_secs(4))),
            LedLine::Show {
                targets: vec![LedTarget::Led(led(3))],
                show: LedState::Solid(NEW_COLOR),
            },
            // A wait at the end ends the line above it (every line lasts until the next wait): counted.
            LedLine::Wait(Some(Duration::from_secs(9))),
        ];
        let (cover, until) = show_cover(&list, &c);
        assert_eq!(cover.leds.len(), 2);
        assert_eq!(until, Duration::from_secs(13) + SHOW_LAST);
    }

    /// A Screen's own key is picked as "This key"; named by itself in the file, a click takes that name off. Played, it's its LED.
    #[test]
    fn a_screens_own_key_is_this_key() {
        let key = Some(led(3));
        let own = LedTarget::Led(led(3));
        let spot = |targets: &[LedTarget], n, key| {
            spot_target(targets, led(n), KeyPart::Background, key).unwrap()
        };
        assert_eq!(spot(&[], 3, key), LedTarget::THIS_KEY);
        assert_eq!(spot(&[own], 3, key), own);
        assert_eq!(spot(&[], 1, key), LedTarget::Led(led(1)));
        assert_eq!(spot(&[], 3, None), own);
        let list = [LedLine::Show {
            targets: vec![LedTarget::THIS_KEY, LedTarget::Led(led(1))],
            show: LedState::Solid(NEW_COLOR),
        }];
        assert_eq!(
            on_key(&list, key)[0].targets(),
            [own, LedTarget::Led(led(1))]
        );
        let (cover, _) = show_cover(&on_key(&list, key), &[canvas()]);
        assert_eq!(cover.leds.len(), 2);
    }

    /// A key's parts, picked after the key: "This key"'s on its own key, by their addresses elsewhere; a round button has none.
    #[test]
    fn a_keys_parts_are_picked_after_it_and_named_by_it() {
        let deck = DeviceId(uuid::Uuid::from_u128(77));
        let at = |s: &str| DeviceLed {
            device: deck,
            led: s.parse().unwrap(),
        };
        let (key, ring) = (at("key:9"), LedTarget::Led(at("key:9:ring")));
        let on = |t: &[LedTarget], part, this| spot_target(t, key, part, this);
        assert_eq!(on(&[], KeyPart::Ring, None), Some(ring));
        assert_eq!(
            on(&[], KeyPart::Ring, Some(key)),
            Some(LedTarget::ThisKey(KeyPart::Ring))
        );
        assert_eq!(on(&[ring], KeyPart::Ring, Some(key)), Some(ring));
        assert_eq!(spot_target(&[], at("round:1"), KeyPart::Data, None), None);
        // What's picked shows and comes off, named by its address or as "This key".
        assert_eq!(picked_parts(&[ring], key, None), [KeyPart::Ring]);
        let this = [LedTarget::THIS_KEY, LedTarget::ThisKey(KeyPart::Data)];
        assert_eq!(
            picked_parts(&this, key, Some(key)),
            [KeyPart::Background, KeyPart::Data]
        );
        assert_eq!(this_key_parts(&[], Some(key)), KeyPart::ALL);
        let round = Some(at("round:1"));
        assert_eq!(this_key_parts(&[], round), [KeyPart::Background]);
        assert_eq!(this_key_parts(&this[1..], None), [KeyPart::Data]);
        // Data on a key with no number (G32).
        let data = LedTarget::ThisKey(KeyPart::Data);
        assert!(no_data(&data, Some(key), &[]) && !no_data(&data, Some(key), &[key]));
        assert!(!no_data(&ring, None, &[]) && !no_data(&data, None, &[]));
        // By the key's name; unnamed, its button's.
        let w = Words::english();
        let mut c = canvas();
        c.device = deck;
        c.spots = vec![LedSpot {
            led: key.led,
            name: Some("Gear".into()),
            ..spot(1, None, None)
        }];
        let name = |c: &LedCanvas, t| target_name(&w, std::slice::from_ref(c), &t, Some(deck));
        assert_eq!(name(&c, ring).as_deref(), Some("Gear: ring"));
        assert_eq!(name(&c, LedTarget::Led(key)).as_deref(), Some("Gear"));
        c.spots[0].name = None;
        assert_eq!(name(&c, ring).as_deref(), Some("Button 9: ring"));
        assert_eq!(name(&c, LedTarget::Led(key)).as_deref(), Some("Button 9"));
        // The round button marked 0; another brand's LED keeps its address.
        assert_eq!(led_name(&w, None, at("round:0").led), "Button 8");
        assert_eq!(
            led_name(&w, None, "onboard:5".parse().unwrap()),
            "onboard:5"
        );
    }

    /// A round button and a touch key have a light of their own; a stick's button 3 has none we know, though it has lights.
    #[test]
    fn whose_buttons_have_their_own_light() {
        let mut deck = canvas();
        deck.device = DeviceId(uuid::Uuid::from_u128(77));
        deck.spots = (LoupedeckLed::all())
            .map(|l| LedSpot {
                led: LedId::Loupedeck(l),
                ..spot(1, None, None)
            })
            .collect();
        let c = [canvas(), deck.clone()];
        let on = |device, control| {
            own_light(&c, InputRef { device, control }).map(|l| l.led.to_string())
        };
        let button = |n| on(deck.device, Control::Button(n));
        assert_eq!(button(8).as_deref(), Some("round:0"));
        assert_eq!(button(3).as_deref(), Some("round:3"));
        assert_eq!(button(20).as_deref(), Some("key:20"));
        assert_eq!(button(21), None, "a knob's push");
        assert_eq!(
            on(deck.device, Control::Axis(sidestick_core::input::Axis::X)),
            None
        );
        assert_eq!(on(dev(), Control::Button(3)), None);
    }

    #[test]
    fn a_preset_is_undone_in_the_editor() {
        let p = LedPreset {
            id: sidestick_core::preset_store::new_id(),
            name: "Gear".into(),
            lines: Vec::new(),
            off: Vec::new(),
            toggle: false,
            on_press: false,
        };
        let mut e = PresetEdit::start(p.clone());
        let mut now = p.clone();
        assert_eq!(e.changed(&now, None), None);
        now.toggle = true;
        assert!(e.changed(&now, None).is_some());
        assert!(e.undo(&mut now).is_some());
        assert!(!now.toggle);
        assert!(e.redo(&mut now).is_some());
        assert!(now.toggle);
        assert!(matches!(
            e.back_to_start(),
            Some(Command::EditLedPreset { preset, .. }) if !preset.toggle
        ));
        assert_eq!(e.back_to_start(), None);
    }
}
