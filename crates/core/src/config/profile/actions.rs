//! File → model: one action.

use std::sync::Arc;
use std::time::Duration;

use super::convert::{ModeIds, control, convert_conditions, mode_by_id, same_zone};
use super::ids::{Kind, parse_id};
use super::macros::{macro_steps, row_axis};
use super::setups::{axis_setup, button_setup, press};
use super::{FileAction, FileLedLine, FileRange, FileRepeat, FileRepeatStop, FileSwitch};
use crate::axis::{AxisRange, AxisSetup};
use crate::button::Press;
use crate::cycle::Plays;
use crate::game::command::{GameAxis, GameCommand, SendOn};
use crate::game::value::Act;
use crate::input::{Control, DeviceId, InputRef};
use crate::keys::{KeyCombo, MouseButton};
use crate::led::{Color, DeviceLed, KeyPart, LedId, LedSequence, LedState};
use crate::macros::{Macro, Repeat, RepeatStop};
use crate::output::{VJoyAxis, VJoyButton, VJoyHat, VJoyId};
use crate::profile::{
    Action, ActionKind, AxisTarget, ItemId, LedGroup, LedLine, LedTarget, Switch, Zone, ZoneName,
};
use crate::screen::Screen;
use crate::set_axis::SetAxis;
use crate::shared::SharedCondition;
use crate::times::Period;
use crate::travel::Travel;

/// The fastest and slowest blink: one blink (on and off) every 100 ms to 10 s.
const MIN_BLINK_MS: u64 = 100;
const MAX_BLINK_MS: u64 = 10_000;

/// The profile's LED groups as a target reads them: its `[[led_group]]` list and the devices whose groups are
/// its own copy (`own_led_groups`, even when the copy has no group left).
#[derive(Clone, Copy)]
pub(super) struct LedGroups<'a> {
    pub list: &'a [LedGroup],
    pub own: &'a std::collections::BTreeSet<DeviceId>,
    /// "All LEDs" (`{ all = true }`) allowed: an app signal's file (DESIGN.md "The LED canvas", point 17).
    pub all_leds: bool,
}

/// What an LED action or a mode's color sets: `device` and `led`, or a `group` by its ID (its device is the
/// group's).
pub(super) fn led_target(
    device: Option<uuid::Uuid>,
    led: Option<&str>,
    group: Option<&str>,
    groups: LedGroups<'_>,
) -> Result<LedTarget, String> {
    match (led, group) {
        (Some(led), None) => {
            let device =
                device.ok_or("an LED needs its `device` (the ID of the device it's on)")?;
            // An app signal lights the device's lights, never a part of a key.
            let led = match groups.all_leds {
                true => LedId::parse_whole(led)?,
                false => led.parse()?,
            };
            Ok(LedTarget::Led(DeviceLed {
                device: DeviceId(device),
                led,
            }))
        }
        (None, Some(text)) => {
            // Its device: the group may be the device's (in the bindings), not in this file.
            let device = DeviceId(
                device.ok_or("a group needs its `device` (the ID of the device it's on)")?,
            );
            let id = parse_id(Kind::Group, text)?;
            // The profile's own copy of that device's groups: the group must be in it (the device's groups are
            // checked when they're mounted).
            if groups.own.contains(&device)
                && !groups.list.iter().any(|g| g.device == device && g.id == id)
            {
                return Err(format!(
                    "no LED group \"{text}\" on that device (no [[led_group]] with that ID)"
                ));
            }
            Ok(LedTarget::Group { device, id })
        }
        (Some(_), Some(_)) => Err("an `led` or a `group`, not both".into()),
        (None, None) => Err("an LED needs its `led` (`\"onboard:3\"`) or a `group`".into()),
    }
}

/// One target of a `targets = [...]` list: an LED, a group, or "All LEDs" (`{ all = true }`) where it's allowed.
fn line_target(t: &super::FileLedRef, groups: LedGroups<'_>) -> Result<LedTarget, String> {
    match t.all {
        Some(true) if !groups.all_leds => {
            Err("\"All LEDs\" (`all = true`) is for the app signals only, not in a profile or an LED preset".into())
        }
        Some(true) if t.device.is_some() || t.led.is_some() || t.group.is_some() => {
            Err("`all = true` is every LED: no `device`, `led` or `group` beside it".into())
        }
        Some(true) => Ok(LedTarget::All),
        _ => match this_key(t.this_key.as_ref())? {
            Some(_) if t.device.is_some() || t.led.is_some() || t.group.is_some() => {
                Err("`this_key` is its own light: no `device`, `led` or `group` beside it".into())
            }
            Some(_) if groups.all_leds => Err("\"This key\" (`this_key`) is one input's own light, not an app signal's".into()),
            Some(part) => Ok(LedTarget::ThisKey(part)),
            None => led_target(t.device, t.led.as_deref(), t.group.as_deref(), groups),
        },
    }
}

/// `this_key = true` (its background), `"data"` or `"ring"`. None: not there, or false.
fn this_key(value: Option<&toml::Value>) -> Result<Option<KeyPart>, String> {
    match value {
        None | Some(toml::Value::Boolean(false)) => Ok(None),
        Some(toml::Value::Boolean(true)) => Ok(Some(KeyPart::Background)),
        Some(v) => (KeyPart::ALL.into_iter())
            .find(|p| p.word().is_some() && p.word() == v.as_str())
            .map(Some)
            .ok_or_else(|| {
                format!("`this_key = {v}`: use true (its background), \"data\" or \"ring\"")
            }),
    }
}

/// An LED action's lines: `{ targets = [...], color = …, blink = "fast" }` (or `sequence`, `blink_ms`), `{ wait_ms = … }`.
pub(super) fn led_lines(
    lines: &[FileLedLine],
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
) -> Result<Vec<LedLine>, String> {
    lines
        .iter()
        .map(|l| {
            let shows = l.targets.is_some()
                || l.color.is_some()
                || l.sequence.is_some()
                || l.blink.is_some()
                || l.blink_ms.is_some();
            // 0.9.2's wait linked to the game: its time, without the game.
            let wait_ms = match (l.wait_ms, &l.wait) {
                (Some(_), Some(_)) => return Err("a line has one wait: `wait_ms`".into()),
                (own, old) => own.or(old.as_ref().map(|w| w.ms)),
            };
            match (wait_ms, shows) {
                (Some(time), false) => time
                    .own("wait_ms", &crate::limits::LED_WAIT_MS)
                    .map(LedLine::Wait),
                (Some(_), _) => {
                    Err("a line is a wait (`wait_ms`) or LEDs with what they show, not both".into())
                }
                (None, _) => {
                    let targets = l.targets.as_deref().unwrap_or_default();
                    if targets.is_empty() {
                        return Err(
                            "an LED line needs its `targets` (each with its `device`)".into()
                        );
                    }
                    let targets = targets
                        .iter()
                        .map(|t| line_target(t, groups))
                        .collect::<Result<Vec<_>, _>>()?;
                    let show = led_show(
                        l.color.as_deref(),
                        l.sequence.as_deref(),
                        blink(l.blink, l.blink_ms)?,
                        l.blink_off.as_deref(),
                        sequences,
                    )?;
                    Ok(LedLine::Show { targets, show })
                }
            }
        })
        .collect()
}

/// How fast it blinks, if it does: `blink = "slow"` or `"fast"`, this PC's times, or its own `blink_ms`.
pub(super) fn blink(
    named: Option<super::FileBlink>,
    ms: Option<u64>,
) -> Result<Option<Period>, String> {
    match (named, ms) {
        (Some(_), Some(_)) => Err("`blink` or `blink_ms`, not both".into()),
        (Some(b), None) => Ok(Some(b.into())),
        (None, Some(ms)) if (MIN_BLINK_MS..=MAX_BLINK_MS).contains(&ms) => {
            Ok(Some(Period::Own(Duration::from_millis(ms))))
        }
        (None, Some(_)) => Err(format!(
            "`blink_ms` (one blink, on and off) goes from {MIN_BLINK_MS} to {MAX_BLINK_MS}"
        )),
        (None, None) => Ok(None),
    }
}

/// What an LED shows: a `color` (solid or blinking) or a `sequence` by name.
pub(super) fn led_show(
    color: Option<&str>,
    sequence: Option<&str>,
    blink: Option<Period>,
    blink_off: Option<&str>,
    sequences: &[Arc<LedSequence>],
) -> Result<LedState, String> {
    match (color, sequence) {
        (Some(c), None) => led_state(c.parse()?, blink, blink_off),
        (None, Some(name)) if blink.is_none() && blink_off.is_none() => {
            Ok(LedState::Sequence(sequence_by_name(sequences, name)?))
        }
        (None, Some(_)) => Err(
            "a sequence says how it blinks in its steps: no `blink_ms` or `blink_off` next to it"
                .into(),
        ),
        (Some(_), Some(_)) => Err("an LED has a `color` or a `sequence`, not both".into()),
        (None, None) => {
            Err("an LED needs its `color` (red, green, …, or #RRGGBB) or a `sequence`".into())
        }
    }
}

pub(super) fn sequence_by_name(
    sequences: &[Arc<LedSequence>],
    name: &str,
) -> Result<Arc<LedSequence>, String> {
    sequences
        .iter()
        .find(|s| same_zone(&s.name, name))
        .cloned()
        .ok_or_else(|| format!("no LED sequence \"{name}\" (add it as a [[led_sequence]])"))
}

/// An LED's color, solid or blinking (`blink` or `blink_ms`, with `blink_off` for its second half).
pub(super) fn led_state(
    color: Color,
    blink: Option<Period>,
    blink_off: Option<&str>,
) -> Result<LedState, String> {
    let between = blink_off.map(str::parse).transpose()?;
    match blink {
        None if between.is_some() => {
            Err("`blink_off` is the second half of a blink: it needs `blink_ms`".into())
        }
        None => Ok(LedState::Solid(color)),
        Some(period) => Ok(LedState::Blink {
            color,
            period,
            between,
        }),
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn convert_action(
    mut file: FileAction,
    modes: &ModeIds,
    zones: &[ZoneName],
    merges: &[ItemId],
    stepped: &[ItemId],
    games: &super::convert::Games,
    macros: &[(String, Macro)],
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
    shared: &[SharedCondition],
) -> Result<Action, String> {
    let link = file.shared_condition.take();
    let own = !file.when.is_empty()
        || !file.when_any.is_empty()
        || file.light.is_some()
        || file.light_preset.is_some()
        || file.light_was_preset.is_some();
    if link.is_some() && own {
        return Err(
            "`shared_condition` or conditions of its own (`when` / `when_any`, `light`), never both: a shared condition's light is in its `[[shared_condition]]`".into(),
        );
    }
    // Linked to an LED preset (DESIGN.md "The LED canvas", point 16), by its ID: its lists and toggle are the
    // preset's, mounted at load ([`crate::led_preset::mount`]).
    let linked = match file.led_preset.take() {
        None => None,
        Some(name) => {
            if file.leds.is_some()
                || file.leds_off.is_some()
                || file.toggle.is_some()
                || file.on_press.is_some()
                || file.was_preset.is_some()
            {
                return Err(
                    "`led_preset` is the action's lists and toggle: no `leds`, `leds_off`, `toggle` or `was_preset` beside it"
                        .into(),
                );
            }
            Some(name.to_link().ok_or("`led_preset` names an LED preset")?)
        }
    };
    let mut action = convert_kind(
        file, modes, zones, merges, stepped, games, macros, sequences, groups, linked,
    )?;
    let Some(text) = link else {
        return Ok(action);
    };
    if !matches!(action.kind, ActionKind::Axis { .. }) {
        return Err("`shared_condition` only goes on an axis action (a preset's condition)".into());
    }
    let id = parse_id(Kind::Shared, &text)?;
    let s = (shared.iter().find(|s| s.id == id)).ok_or_else(|| {
        format!("no shared condition \"{text}\" (no [[shared_condition]] with that ID)")
    })?;
    action.shared = Some(id);
    action.when = s.when.clone();
    Ok(action)
}

/// A saturation's or a trim's maximum, checked.
pub(super) fn saturation_max(max: u8) -> Result<u8, String> {
    let range = crate::saturation::MAX;
    match range.contains(&max) {
        true => Ok(max),
        false => Err(format!(
            "`max` is a saturation's or a trim's, in %: {} to {}",
            range.start(),
            range.end()
        )),
    }
}

/// How strong an output of the stack's axis is (DESIGN.md "Saturation"): `saturation = { vjoy = 1, axis = "x" }`, `max = 30` (or
/// `saturation_preset`) and what moves it, `by = { device = "…", axis = "z" }` or `{ stepped_axis = "sa5" }`. `when`: its
/// conditions, read as any action's.
pub(super) fn saturation(
    mut file: FileAction,
    on: InputRef,
    stepped: &[ItemId],
    when: impl Fn(&FileAction) -> Result<crate::condition::Conditions, String>,
    screen: impl Fn(super::FileScreen) -> Result<Screen, String>,
) -> Result<Action, String> {
    let when = when(&file)?;
    let to = (file.saturation.take()).ok_or(
        "`max` and `by` go with `saturation` or `trim`, `saturation_preset` with `saturation`",
    )?;
    let target = acts_on(to, "saturation")?;
    let preset = match (file.saturation_preset.take(), &file.max) {
        (Some(_), Some(_)) => {
            return Err("`saturation_preset` is the maximum: no `max` beside it".into());
        }
        (Some(l), None) => Some(
            l.to_link()
                .ok_or("`saturation_preset` names a saturation preset")?,
        ),
        (None, _) => None,
    };
    let max = match file.max.take() {
        Some(max) => saturation_max(max)?,
        None => crate::saturation::MAX_DEFAULT,
    };
    let by = moved_by(file.by.take(), on, stepped, "saturation")?;
    let was_preset = file.was_preset.take();
    if was_preset.is_some() && preset.is_some() {
        return Err("`was_preset` is for a saturation of its own, not a linked one".into());
    }
    let screen = (file.screen.take()).map(screen).transpose()?.map(Box::new);
    let enabled = file.enabled.take().unwrap_or(true);
    (file.light, file.light_preset, file.light_was_preset) = (None, None, None);
    if !file.is_empty() {
        return Err(
            "a saturation is its output, `max` (or `saturation_preset`), `by` and `screen`, nothing else"
                .into(),
        );
    }
    Ok(Action {
        enabled,
        when,
        ..Action::new(ActionKind::Saturation(crate::saturation::Saturation {
            target,
            max,
            by,
            preset,
            was_preset,
            screen,
        }))
    })
}

/// What a device's screen shows of the stack's input (DESIGN.md "The Screen action"), alone in its table: no conditions of its own.
pub(super) fn screen(
    mut file: FileAction,
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
) -> Result<Action, String> {
    if !(file.when.is_empty() && file.when_any.is_empty()) {
        return Err("a `screen` has no `when` of its own: one per key and mode, so its mode decides (its stack's `when` still counts)".into());
    }
    let f = file.screen.take().unwrap_or_default();
    let enabled = file.enabled.take().unwrap_or(true);
    if !file.is_empty() {
        return Err("a `screen` action is its `screen = { … }`, nothing else".into());
    }
    Ok(Action {
        enabled,
        ..Action::new(ActionKind::Screen(screen_of(f, sequences, groups)?))
    })
}

/// A saturation's or a trim's own (DESIGN.md "A built-in screen"): the key, its name and its light; what it shows is the amount.
pub(super) fn built_in_screen(
    mut f: super::FileScreen,
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
) -> Result<Screen, String> {
    if f.on.is_none() {
        return Err("`screen` beside a `saturation` or a `trim` says the key: `on`".into());
    }
    let ends = f.from.is_some() || f.to.is_some();
    let picture = f.icon.is_some() || f.picture.is_some();
    let words = f.text.is_some() || picture || f.again.is_some();
    if words || f.value.is_some() || f.decimals.is_some() || ends {
        return Err("`screen` beside a `saturation` or a `trim` shows the amount: its `name` and its `look`, no `text`, `icon`, `picture`, `value`, `decimals`, `from`, `to` or `again`".into());
    }
    f.value = Some(super::FileScreenValue::Output);
    screen_of(f, sequences, groups)
}

fn screen_of(
    f: super::FileScreen,
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
) -> Result<Screen, String> {
    use crate::screen::{
        DECIMALS_MOST, DeviceScreen, Ends, LINES, NAME_MOST, ScreenLight, Shows, TEXT_MOST,
    };
    if f.color.is_some() || f.blink.is_some() {
        return Err("`screen` has no `color` or `blink` any more: its text is black or white, its key's light blinks (`leds = [{ targets = [{ this_key = true }], color = \"red\", blink = \"slow\" }]`)".into());
    }
    if f.held.is_some() {
        return Err("`screen` has no `held` any more: it shows as long as its stack runs, with a second text if you want (`again = { text = \"…\" }`)".into());
    }
    let on = match f.on {
        None => None,
        Some(on) => Some(DeviceScreen {
            device: DeviceId(on.device),
            screen: screen_id(&on)?,
        }),
    };
    let stays = (f.stays_ms)
        .map(|ms| crate::limits::check("screen.stays_ms", ms, &crate::limits::STRIP_MS))
        .transpose()?
        .map(Duration::from_millis);
    let short = |what: &str, text: String, most: usize| match text.chars().count() <= most {
        true => Ok(text),
        false => Err(format!("`screen.{what}` is {most} characters at most")),
    };
    let words = |what: &str, text: String| match text.lines().count() > LINES {
        true => Err(format!("`screen.{what}` has {LINES} lines at most")),
        false => short(what, text, TEXT_MOST),
    };
    let look = value_look(f.look, f.turned)?;
    let ends = Ends {
        from: f.from,
        to: f.to,
    };
    if f.value.is_none() && (f.look.is_some() || !ends.is_empty()) {
        return Err("`screen`: `look`, `from` and `to` go with a `value`; beside a `text`, `icon` names an icon and `picture` a picture of yours".into());
    }
    let pictured = f.icon.is_some() || f.picture.is_some();
    if f.value.is_some() && pictured {
        return Err(
            "`screen.icon` and `screen.picture` go with a `text`, their name, not a `value`".into(),
        );
    }
    if f.icon.is_some() && f.picture.is_some() {
        return Err("`screen` has an `icon` or a `picture`, not both".into());
    }
    if !ends.is_valid() {
        return Err("`screen`: `from` is under `to`".into());
    }
    let strip = on.map(|on| on.screen.is_strip());
    if strip == Some(true) && (pictured || !look.on_strip()) {
        return Err(
            "a strip's part is narrow: a `text`, or a `value` as a \"number\" or a \"bar\"".into(),
        );
    }
    let icon = f.icon.map(|i| i.parse()).transpose()?;
    let picture = f.picture.map(|p| p.parse()).transpose()?;
    let second = (f.again.as_ref().and_then(|a| a.picture.as_ref()))
        .map(|p| p.parse())
        .transpose()?;
    if second.is_some() && picture.is_none() {
        return Err("`screen.again.picture` is another one than the first text's `picture`".into());
    }
    let shows = match (f.text, f.value) {
        (Some(text), None) => {
            if f.name.is_some() || f.decimals.is_some() {
                return Err("`screen`: `name` and `decimals` go with `value`, not a `text`".into());
            }
            match (icon, picture) {
                (Some(icon), _) => Shows::Icon {
                    icon,
                    name: short("text", text, NAME_MOST)?,
                },
                (None, Some(picture)) => Shows::Picture {
                    picture,
                    second,
                    name: short("text", text, NAME_MOST)?,
                },
                (None, None) => Shows::Text(words("text", text)?),
            }
        }
        (None, Some(value)) => {
            let decimals = f.decimals.unwrap_or(0);
            if decimals > DECIMALS_MOST {
                return Err(format!("`screen.decimals` is 0 to {DECIMALS_MOST}"));
            }
            Shows::Value {
                name: short("name", f.name.unwrap_or_default(), NAME_MOST)?,
                raw: value == super::FileScreenValue::Input,
                decimals,
                look,
                ends,
            }
        }
        _ => {
            return Err(
                "`screen` shows a `text`, or its input's `value` (\"output\" or \"input\")".into(),
            );
        }
    };
    if shows.is_value() && f.again.is_some() {
        return Err("`screen.again` is a second text: it goes with a `text`, not a `value`".into());
    }
    let own_lists = f.leds.is_some() || f.again.as_ref().is_some_and(|a| a.leds.is_some());
    let preset = match f.led_preset {
        None => None,
        Some(_) if own_lists || f.was_preset.is_some() => {
            return Err(
                "`screen.led_preset` is its light's lists: no `leds` or `was_preset` beside it"
                    .into(),
            );
        }
        Some(name) => Some(name.to_link().ok_or("`led_preset` names an LED preset")?),
    };
    if strip == Some(true) && (own_lists || preset.is_some()) {
        return Err(
            "a strip has no light: `screen.background` is the color behind its words".into(),
        );
    }
    if strip == Some(false) && f.background.is_some() {
        return Err("`screen.background` is a strip's: a key has its light (`leds = [{ targets = [{ this_key = true }], color = \"blue\" }]`)".into());
    }
    let list = |lines: Option<Vec<FileLedLine>>| {
        led_lines(lines.as_deref().unwrap_or_default(), sequences, groups)
    };
    let off = list(f.leds)?;
    let (again, lines) = match f.again {
        None => (None, Vec::new()),
        Some(a) => (Some(words("again.text", a.text)?), list(a.leds)?),
    };
    Ok(Screen {
        on,
        shows,
        again,
        light: ScreenLight {
            lines,
            off,
            preset,
            was_preset: f.was_preset,
        },
        background: f.background.map(|c| c.parse::<Color>()).transpose()?,
        stays,
    })
}

fn value_look(
    look: Option<super::FileLook>,
    turned: Option<super::FileTurned>,
) -> Result<crate::screen::ValueLook, String> {
    use super::{FileLook, FileTurned};
    use crate::screen::{Turned, ValueLook};
    if turned.is_some() && look != Some(FileLook::Dial) {
        return Err("`screen.turned` is a dial's (`look = \"dial\"`)".into());
    }
    Ok(match look {
        None | Some(FileLook::Number) => ValueLook::Number,
        Some(FileLook::Ring) => ValueLook::Ring,
        Some(FileLook::Dial) => ValueLook::Dial(match turned {
            None | Some(FileTurned::Up) => Turned::Up,
            Some(FileTurned::Right) => Turned::Right,
            Some(FileTurned::Down) => Turned::Down,
            Some(FileTurned::Left) => Turned::Left,
        }),
        Some(FileLook::Bar) => ValueLook::Bar,
        Some(FileLook::Graph) => ValueLook::Graph,
    })
}

fn screen_id(on: &super::FileScreenOn) -> Result<crate::screen::ScreenId, String> {
    use crate::screen::{ScreenId, Side, Third};
    let id = match (on.button, on.strip, on.part) {
        (Some(n), None, None) if n > 0 => Some(ScreenId::Button(n)),
        (None, Some(strip), Some(part)) => Some(ScreenId::Strip(
            match strip {
                super::FileSide::Left => Side::Left,
                super::FileSide::Right => Side::Right,
            },
            match part {
                super::FileThird::Top => Third::Top,
                super::FileThird::Middle => Third::Middle,
                super::FileThird::Bottom => Third::Bottom,
            },
        )),
        _ => None,
    };
    id.filter(|_| DeviceId(on.device).is_physical())
        .ok_or_else(|| {
            "`screen.on` is a device's button, numbered from 1, or a `part` of its `strip`".into()
        })
}

/// What another axis adds to an output of the stack's axis (DESIGN.md "Trim"): `trim = { vjoy = 1, axis = "y" }`, `max = 30`, `by`
/// as a saturation's, `invert = true`. `when`: its conditions, read as any action's.
pub(super) fn trim(
    mut file: FileAction,
    on: InputRef,
    stepped: &[ItemId],
    when: impl Fn(&FileAction) -> Result<crate::condition::Conditions, String>,
    screen: impl Fn(super::FileScreen) -> Result<Screen, String>,
) -> Result<Action, String> {
    let when = when(&file)?;
    let to = file.trim.take().ok_or("a trim says its output")?;
    let trim = crate::trim::Trim {
        target: acts_on(to, "trim")?,
        max: (file.max.take()).map_or(Ok(crate::saturation::MAX_DEFAULT), saturation_max)?,
        by: moved_by(file.by.take(), on, stepped, "trim")?,
        invert: file.invert.take().unwrap_or_default(),
        screen: (file.screen.take()).map(screen).transpose()?.map(Box::new),
    };
    let enabled = file.enabled.take().unwrap_or(true);
    (file.light, file.light_preset, file.light_was_preset) = (None, None, None);
    if !file.is_empty() {
        return Err(
            "a trim is its output, `max`, `by`, `invert` and `screen`, nothing else".into(),
        );
    }
    Ok(Action {
        enabled,
        when,
        ..Action::new(ActionKind::Trim(trim))
    })
}

/// An axis moved by steps put at a place (DESIGN.md "Set an axis"): `set_axis = { stepped_axis = "sa5", to = 0 }` and its press.
/// `when`: its conditions, read as any action's.
pub(super) fn set_axis(
    mut file: FileAction,
    stepped: &[ItemId],
    when: impl Fn(&FileAction) -> Result<crate::condition::Conditions, String>,
) -> Result<Action, String> {
    let (when, press) = (when(&file)?, press(&file)?);
    let set = (file.set_axis.take()).ok_or("`set_axis` says the axis and its place")?;
    let set = axis_set(&set, stepped)?;
    let enabled = file.enabled.take().unwrap_or(true);
    (file.press, file.press_ms) = (None, None);
    (file.light, file.light_preset, file.light_was_preset) = (None, None, None);
    if !file.is_empty() {
        return Err(
            "`set_axis` puts an axis at a place, nothing else: only `press` beside it".into(),
        );
    }
    Ok(Action {
        enabled,
        when,
        press,
        ..Action::new(ActionKind::SetAxis(set))
    })
}

/// An action's `set_axis` or a cycle's row's. An axis that isn't in the profile any more is none, as if deleted now (T21).
fn axis_set(f: &super::FileSetAxis, stepped: &[ItemId]) -> Result<SetAxis, String> {
    let axis = match &f.stepped_axis {
        Some(id) => stepped_at(id, stepped)?,
        None => None,
    };
    let set = SetAxis { axis, to: f.to };
    match set.is_valid() {
        true => Ok(set),
        false => Err("`set_axis`: `to` is a place on the axis, in %: -100 to 100".into()),
    }
}

/// The axis moved by steps with this ID, if it's still in the profile.
fn stepped_at(id: &str, stepped: &[ItemId]) -> Result<Option<InputRef>, String> {
    let id = parse_id(Kind::Stepped, id)?;
    Ok((stepped.iter().position(|s| *s == id)).map(crate::stepped::stepped_input))
}

/// The output a saturation or a trim acts on.
fn acts_on(to: super::FileAxisOutput, what: &str) -> Result<AxisTarget, String> {
    match (to.vjoy, to.axis, &to.game, &to.game_axis) {
        (Some(vjoy), Some(axis), None, None) => Ok(VJoyAxis {
            device: VJoyId(vjoy),
            axis: axis.into(),
        }
        .into()),
        (None, None, Some(game), Some(name)) => Ok(AxisTarget::Game(GameAxis::named(game, name)?)),
        _ => Err(format!(
            "`{what}` is the axis output it acts on: `vjoy` and `axis`, or `game` and `game_axis`"
        )),
    }
}

/// `by`, never the axis itself.
fn moved_by(
    by: Option<super::FileInput>,
    on: InputRef,
    stepped: &[ItemId],
    what: &str,
) -> Result<Option<InputRef>, String> {
    let by = by.map_or(Ok(None), |f| mover(&f, stepped))?;
    match by == Some(on) {
        true => Err(format!(
            "`by` is another axis: one can't move its own {what}"
        )),
        false => Ok(by),
    }
}

/// What moves a saturation or a trim. An axis moved by steps that isn't in the profile any more (deleted while the stack was parked)
/// moves nothing, as if deleted now.
fn mover(f: &super::FileInput, stepped: &[ItemId]) -> Result<Option<InputRef>, String> {
    let other = f.button.is_some()
        || f.hat.is_some()
        || f.zone.is_some()
        || f.merge.is_some()
        || super::convert::names_a_game(super::convert::game_fields!(f));
    match (f.device, f.axis, &f.stepped_axis) {
        (None, None, Some(id)) if !other => stepped_at(id, stepped),
        (Some(device), Some(axis), None) if !other && !DeviceId(device).is_game() => {
            Ok(Some(InputRef {
                device: DeviceId(device),
                control: Control::Axis(axis.into()),
            }))
        }
        _ => Err("`by` is a device's axis or a `stepped_axis`".into()),
    }
}

#[allow(clippy::too_many_arguments)] // as `convert_action`: the parts of a profile an action reads
fn convert_kind(
    file: FileAction,
    modes: &ModeIds,
    zones: &[ZoneName],
    merges: &[ItemId],
    stepped: &[ItemId],
    games: &super::convert::Games,
    macros: &[(String, Macro)],
    sequences: &[Arc<LedSequence>],
    groups: LedGroups<'_>,
    linked: Option<crate::preset_store::PresetLink>,
) -> Result<Action, String> {
    let when = convert_conditions(&file.when, &file.when_any, zones, merges, games)?;
    let when = super::convert::with_light(when, super::file_light!(file), sequences, groups)?;
    let has_axis_only_settings = file.range.is_some()
        || file.part.is_some()
        || file.deadzone.is_some()
        || file.curve.is_some()
        || file.limit.is_some()
        || file.smoothing.is_some()
        || file.smoothing_ms.is_some();
    let has_axis_settings = has_axis_only_settings || file.invert.is_some();
    let has_button_settings =
        file.pulse.is_some() || file.pulse_ms.is_some() || file.toggle.is_some();
    let press = press(&file)?;
    let preset = match &file.preset {
        Some(l) => Some(l.to_link().ok_or("`preset` names a preset")?),
        None => None,
    };
    // The cockpit's brightness (DESIGN.md "Brightness"): its direction and its press only.
    if let Some(word) = &file.brightness {
        let alone = file.to.is_none()
            && file.switch.is_none()
            && file.zone.is_none()
            && file.leds.is_none()
            && file.leds_off.is_none()
            && linked.is_none()
            && file.steps.is_none()
            && file.macro_preset.is_none()
            && file.rows.is_none()
            && file.was_preset.is_none()
            && file.on_press.is_none()
            && file.send.is_none()
            && file.blink_ms.is_none()
            && file.blink_off.is_none()
            && file.repeat_ms.is_none()
            && file.repeat.is_none()
            && !has_axis_settings
            && !has_button_settings
            && preset.is_none();
        if !alone {
            return Err(
                "`brightness` steps the cockpit's brightness, nothing else: no `to`, `switch`, `steps`, `leds`, `rows`, \
                 invert, pulse, toggle or repeat beside it (held, it repeats by itself)"
                    .into(),
            );
        }
        let turn = crate::brightness::Turn::parse(word)
            .ok_or_else(|| format!("`brightness` is \"up\" or \"down\", not \"{word}\""))?;
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            when,
            press,
            ..Action::new(ActionKind::Brightness { turn })
        });
    }
    // A cycle (DESIGN.md "The cycle"): its rows only. Its press is its own (a step on a release, a hold re-arms row 1).
    if let Some(rows) = &file.rows {
        let alone = file.to.is_none()
            && file.switch.is_none()
            && file.zone.is_none()
            && file.leds.is_none()
            && file.leds_off.is_none()
            && linked.is_none()
            && file.steps.is_none()
            && file.macro_preset.is_none()
            && file.was_preset.is_none()
            && file.on_press.is_none()
            && file.repeat_ms.is_none()
            && file.repeat.is_none()
            && file.press.is_none()
            && file.press_ms.is_none()
            && !has_axis_settings
            && !has_button_settings
            && preset.is_none();
        if !alone {
            return Err(
                "`rows` is a cycle of its own: no `to`, `switch`, `steps`, `leds`, `press`, pulse, toggle, repeat \
                 or axis setting beside it (a press steps it on its release, a hold re-arms row 1)"
                    .into(),
            );
        }
        let rows_file = rows;
        let rows = (rows.iter().enumerate())
            .map(|(i, row)| {
                let plays = match row_axis(&row.steps) {
                    Some(set) => set.and_then(|s| axis_set(s, stepped)).map(Plays::SetAxis),
                    None => (macro_steps(&row.steps).map(Plays::Steps)).map_err(|p| p.join("; ")),
                }
                .map_err(|p| format!("`rows`, row {}: {p}", i + 1))?;
                // The game state it sets (step 5): read as any game input, so a rename follows it.
                let sets = match &row.sets {
                    Some(s) => Some(
                        super::convert::game_ref(
                            (Some(&s.game), None, Some(&s.state), Some(&s.is), None),
                            false,
                            games,
                        )
                        .unwrap_or_else(|| Err("`sets` names a game state".into()))
                        .map_err(|e| format!("`rows`, row {}: `sets`: {e}", i + 1))?,
                    ),
                    None => None,
                };
                Ok(crate::cycle::CycleRow { plays, sets })
            })
            .collect::<Result<Vec<_>, String>>()?;
        crate::cycle::check_rows(&rows).map_err(|e| format!("`rows`: {e}"))?;
        // One game input per cycle: each row a value of the same state, never two inputs that could be on at once.
        // Checked here, where the names are (an input is a number elsewhere).
        let mut tagged = rows_file.iter().filter_map(|r| r.sets.as_ref());
        if let Some(first) = tagged.next()
            && let Some(at) = rows_file.iter().position(|r| {
                r.sets
                    .as_ref()
                    .is_some_and(|s| (&s.game, &s.state) != (&first.game, &first.state))
            })
        {
            return Err(format!(
                "`rows`: row {}: every row sets a value of the same game state (one game input per cycle)",
                at + 1
            ));
        }
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Cycle { rows },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    if let Some(zone) = &file.zone {
        let alone = file.to.is_none()
            && file.switch.is_none()
            && !has_axis_settings
            && !has_button_settings
            && press == Press::Any
            && preset.is_none();
        if !alone {
            return Err(
                "a zone is its ID, its name and its range (`in`), nothing else: what its button does goes on the \n                 zone's own stack (`from = { zone = … }`)"
                    .into(),
            );
        }
        let (low, high, number) = zone_range(zone)?;
        let index = zones
            .iter()
            .position(|z| parse_id(Kind::Zone, &zone.id) == Ok(z.id))
            .ok_or("zone not collected")?;
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Zone(Zone {
                zone: index,
                low,
                high,
                one_sided: matches!(zone.range, Some(FileRange::OneSided)),
                number,
            }),
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    // A macro (DESIGN.md "The stack editor", point 9): the button's own `steps`, or `macro_preset` (its steps mounted
    // at load, [`crate::macro_preset::mount`]); the repeat is the button's either way.
    if file.steps.is_some() || file.macro_preset.is_some() {
        if file.to.is_some()
            || file.switch.is_some()
            || file.leds.is_some()
            || file.leds_off.is_some()
        {
            return Err(
                "`steps` is a macro of its own: no `to`, `switch` or `leds` beside it".into(),
            );
        }
        if has_axis_settings || has_button_settings || preset.is_some() || file.on_press.is_some() {
            return Err(
                "a macro runs as a whole: no range, deadzone, curve, invert, pulse, toggle or preset (its \
                 steps say what's held)"
                    .into(),
            );
        }
        let (steps, link) = match (&file.steps, &file.macro_preset) {
            (Some(_), Some(_)) => {
                return Err("`macro_preset` is the macro's steps: no `steps` beside it".into());
            }
            (None, Some(name)) => {
                let link = name
                    .to_link()
                    .ok_or("`macro_preset` names a macro preset")?;
                if file.was_preset.is_some() {
                    return Err("`was_preset` is for a macro of its own, not a linked one".into());
                }
                (Macro::default(), Some(link))
            }
            (Some(list), None) => (
                macro_steps(list).map_err(|p| format!("`steps`: {}", p.join("; ")))?,
                None,
            ),
            (None, None) => unreachable!("one of them, above"),
        };
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Macro {
                steps,
                repeat: repeat(&file)?,
                preset: link,
                was_preset: file.was_preset.clone(),
            },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    // An LED action as lines (DESIGN.md "The LED canvas", point 16): `leds`, and `leds_off` (a toggle's "Press again").
    if file.leds.is_some() || file.leds_off.is_some() || linked.is_some() {
        if file.to.is_some() || file.switch.is_some() {
            return Err("`leds` is an LED action of its own: no `to` or `switch` beside it".into());
        }
        if has_axis_settings || preset.is_some() {
            return Err(
                "range, deadzone, curve, invert and presets only apply to axis actions".into(),
            );
        }
        if file.blink.is_some() || file.blink_ms.is_some() || file.blink_off.is_some() {
            return Err("in `leds`, each line says how it blinks (`blink`): no `blink_ms` or `blink_off` on the action".into());
        }
        let (lines, off) = match linked {
            // Mounted at load: empty until then.
            Some(_) => (Vec::new(), Vec::new()),
            None => (
                led_lines(file.leds.as_deref().unwrap_or_default(), sequences, groups)?,
                led_lines(
                    file.leds_off.as_deref().unwrap_or_default(),
                    sequences,
                    groups,
                )?,
            ),
        };
        let setup = button_setup(&file, press)?;
        if linked.is_none() && !lines.iter().chain(&off).any(|l| !l.targets().is_empty()) {
            return Err("`leds` needs at least one line with its `targets`".into());
        }
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Led {
                setup,
                lines,
                off,
                was_preset: file.was_preset.clone(),
                preset: linked,
                on_press: file.on_press.unwrap_or(false),
            },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    let to = match (&file.to, &file.switch) {
        (Some(_), Some(_)) => return Err("an action has `to` or `switch`, not both".into()),
        (None, None) => {
            return Err(
                "an action needs `to` (a vJoy output), `switch` (a mode) or `zone` (on an axis)"
                    .into(),
            );
        }
        (None, Some(switch)) => {
            if has_axis_settings || has_button_settings {
                return Err(
                    "a switch reads its button as it is: no range, deadzone, curve, invert, pulse or toggle"
                        .into(),
                );
            }
            if preset.is_some() {
                return Err("`preset` only applies to axis actions".into());
            }
            let switch = match switch {
                FileSwitch::Hard(m) => Switch::Hard(mode_by_id(modes, m)?),
                FileSwitch::Temporary(m) => Switch::Temporary(mode_by_id(modes, m)?),
                FileSwitch::Toggle(m) => Switch::Toggle(mode_by_id(modes, m)?),
                FileSwitch::Parent => Switch::Parent,
            };
            if let Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m) = switch
                && m.is_game_state()
            {
                return Err("a game state is picked by the game: no switch goes to it".into());
            }
            match (switch, press) {
                (Switch::Toggle(_), Press::Short(_) | Press::Long(_)) => {
                    return Err("a toggle switch reacts to every press for now: no `press` (EDGE_CASES O12)".into());
                }
                (Switch::Temporary(_), Press::Short(_)) => {
                    return Err("a temporary switch on a short press would end at once: use `press = \"long\"`".into());
                }
                _ => {}
            }
            return Ok(Action {
                enabled: file.enabled.unwrap_or(true),
                kind: ActionKind::Switch(switch),
                when,
                press,
                preset: None,
                part: None,
                was_preset: None,
                shared: None,
            });
        }
        (Some(to), None) => to,
    };
    let act = super::macros::value_act(to.set, (to.hold, to.then), to.step, to.wrap)?;
    if act.is_some() && to.game.is_none() {
        return Err("`set`, `hold` and `step` go with a game command (`game` and `name`)".into());
    }
    // A game's axis (output to the game, its axes): an axis action with another output, alone in `to`.
    if let Some(name) = &to.game_axis {
        let Some(game) = &to.game else {
            return Err("a game's axis is `to = { game = \"…\", game_axis = \"…\" }`: both".into());
        };
        let alone = to.command.is_none()
            && to.name.is_none()
            && to.vjoy.is_none()
            && to.axis.is_none()
            && to.button.is_none()
            && to.hat.is_none()
            && to.key.is_none()
            && to.mouse.is_none()
            && to.macro_name.is_none()
            && to.device.is_none()
            && to.led.is_none()
            && to.group.is_none()
            && to.targets.is_none()
            && to.color.is_none()
            && to.off.is_none()
            && to.sequence.is_none()
            && to.off_sequence.is_none();
        if !alone {
            return Err("a game's axis is alone in `to`: `game` and `game_axis` only".into());
        }
        if file.send.is_some() {
            return Err("`send` is a game command's only".into());
        }
        if press != Press::Any {
            return Err("`press` only applies to button actions and mode switches".into());
        }
        if act.is_some() {
            return Err(
                "`set`, `hold` and `step` are a button's: an axis drives the value over its range"
                    .into(),
            );
        }
        let target = AxisTarget::Game(GameAxis::named(game, name)?);
        return axis_action(
            file,
            target,
            when,
            press,
            preset,
            has_axis_settings,
            has_button_settings,
        );
    }
    // A command sent to a game (IDEAS.md "Output to the game"): a button action with another output, alone in `to`.
    if to.game.is_some() || to.command.is_some() || to.name.is_some() {
        let (game, name, typed) = match (&to.game, &to.command, &to.name) {
            (Some(game), Some(key), None) => (game, key, false),
            (Some(game), None, Some(name)) => (game, name, true),
            (_, Some(_), Some(_)) => {
                return Err(
                    "a game command is `command` (the add-on's list) or `name` (yours), not both"
                        .into(),
                );
            }
            _ => {
                return Err(
                    "a game command is `to = { game = \"…\", command = \"…\" }`: both".into(),
                );
            }
        };
        let alone = to.vjoy.is_none()
            && to.axis.is_none()
            && to.button.is_none()
            && to.hat.is_none()
            && to.key.is_none()
            && to.mouse.is_none()
            && to.macro_name.is_none()
            && to.device.is_none()
            && to.led.is_none()
            && to.group.is_none()
            && to.targets.is_none()
            && to.color.is_none()
            && to.off.is_none()
            && to.sequence.is_none()
            && to.off_sequence.is_none();
        if !alone {
            return Err("a game command is alone in `to`: `game` and `command` only".into());
        }
        if has_axis_only_settings || preset.is_some() {
            return Err("range, deadzone, curve and presets only apply to axis actions".into());
        }
        let send = match file.send.as_deref() {
            None => SendOn::On,
            Some(w) => SendOn::parse(w).ok_or_else(|| {
                format!("`send` is \"on\", \"on-release\" or \"on-and-off\", not \"{w}\"")
            })?,
        };
        // A value's: "Set to" on the press or the release, "Hold at" and "Step" with nothing to pick.
        let act = match (act, send) {
            (None, on) => Act::Send(on),
            (Some(Act::Set { to, .. }), SendOn::On | SendOn::OnRelease) => Act::Set {
                to,
                on_release: send == SendOn::OnRelease,
            },
            (Some(act), SendOn::On) => act,
            (Some(_), _) => {
                return Err(
                    "`send` on a value: \"on-release\", with a `set` only (a set each way is two actions)"
                        .into(),
                );
            }
        };
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Game {
                setup: button_setup(&file, press)?,
                command: match typed {
                    true => GameCommand::typed(game, name)?,
                    false => GameCommand::new(game, name)?,
                },
                act,
            },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    if file.send.is_some() {
        return Err("`send` is a game command's only".into());
    }
    // A macro: started by the button, once or repeated.
    if let Some(name) = &to.macro_name {
        let alone = to.vjoy.is_none()
            && to.axis.is_none()
            && to.button.is_none()
            && to.hat.is_none()
            && to.key.is_none()
            && to.mouse.is_none()
            && to.led.is_none();
        if !alone {
            return Err("`to = { macro = … }` names a macro, nothing else".into());
        }
        if has_axis_settings || has_button_settings || preset.is_some() {
            return Err(
                "a macro runs as a whole: no range, deadzone, curve, invert, pulse, toggle or preset (its \
                 steps say what's held)"
                    .into(),
            );
        }
        // A hand-written `[[macro]]` (still read): the button gets its own copy, written in its action on the next save.
        let steps = macros
            .iter()
            .find(|(n, _)| same_zone(n, name))
            .map(|(_, m)| m.clone())
            .ok_or_else(|| format!("no macro \"{name}\" (add it as a [[macro]])"))?;
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Macro {
                steps,
                repeat: repeat(&file)?,
                preset: None,
                was_preset: None,
            },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    if file.repeat_ms.is_some() || file.repeat.is_some() {
        return Err(
            "`repeat_ms` and `repeat` only apply to a macro (`steps` or `macro_preset`)".into(),
        );
    }
    let led_fields = to.device.is_some()
        || to.color.is_some()
        || to.off.is_some()
        || to.sequence.is_some()
        || to.off_sequence.is_some();
    let is_led = to.led.is_some() || to.group.is_some() || to.targets.is_some();
    let blinks = file.blink.is_some() || file.blink_ms.is_some() || file.blink_off.is_some();
    if !is_led && (led_fields || blinks) {
        return Err(
            "`device`, `color`, `off`, `sequence`, `off_sequence`, `blink_ms` and `blink_off` only apply to an \
             LED (`to = { led = … }`, `to = { group = … }` or `to = { targets = […] }`)"
                .into(),
        );
    }
    // An LED: a button action with an LED as its output (DESIGN.md "LED control").
    if is_led {
        let alone = to.vjoy.is_none()
            && to.axis.is_none()
            && to.button.is_none()
            && to.hat.is_none()
            && to.key.is_none()
            && to.mouse.is_none();
        if !alone {
            return Err(
                "`to = { led = … }` is an LED with its `device` and `color`, `to = { group = … }` a group, `to = { targets = […] }` a list of them, nothing else".into(),
            );
        }
        if has_axis_only_settings || preset.is_some() {
            return Err("range, deadzone, curve and presets only apply to axis actions".into());
        }
        let targets = match &to.targets {
            None => vec![led_target(
                to.device,
                to.led.as_deref(),
                to.group.as_deref(),
                groups,
            )?],
            Some(list) => {
                if to.device.is_some() || to.led.is_some() || to.group.is_some() {
                    return Err(
                        "`targets = […]` names each LED and group with its `device`: no `device`, `led` or `group` beside it".into(),
                    );
                }
                if list.is_empty() {
                    return Err(
                        "`targets = []` lists no LED: an LED action needs at least one".into(),
                    );
                }
                list.iter()
                    .map(|t| line_target(t, groups))
                    .collect::<Result<Vec<_>, _>>()?
            }
        };
        let show = led_show(
            to.color.as_deref(),
            to.sequence.as_deref(),
            blink(file.blink, file.blink_ms)?,
            file.blink_off.as_deref(),
            sequences,
        )?;
        let off = match (&to.off, &to.off_sequence) {
            (None, None) => None,
            (Some(c), None) => Some(LedState::Solid(c.parse()?)),
            (None, Some(name)) => Some(LedState::Sequence(sequence_by_name(sequences, name)?)),
            (Some(_), Some(_)) => return Err("an LED has `off` or `off_sequence`, not both".into()),
        };
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            // The old form: one line, its `off` one line on the same targets.
            kind: ActionKind::Led {
                setup: button_setup(&file, press)?,
                off: off
                    .map(|show| LedLine::Show {
                        targets: targets.clone(),
                        show,
                    })
                    .into_iter()
                    .collect(),
                lines: vec![LedLine::Show { targets, show }],
                preset: None,
                was_preset: file.was_preset.clone(),
                on_press: file.on_press.unwrap_or(false),
            },
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    // A key or a mouse button: a button action with another output.
    if to.key.is_some() || to.mouse.is_some() {
        let alone = to.vjoy.is_none()
            && to.axis.is_none()
            && to.button.is_none()
            && to.hat.is_none()
            && !(to.key.is_some() && to.mouse.is_some());
        if !alone {
            return Err(
                "`to` is a vJoy output (`vjoy` with an axis, button or hat), a `key` or a `mouse` button: one of them"
                    .into(),
            );
        }
        if has_axis_only_settings || preset.is_some() {
            return Err("range, deadzone, curve and presets only apply to axis actions".into());
        }
        let setup = button_setup(&file, press)?;
        let kind = match (&to.key, &to.mouse) {
            (Some(keys), _) => ActionKind::Key {
                setup,
                keys: KeyCombo::parse(keys)?,
            },
            (None, Some(name)) => {
                let button = MouseButton::parse(name).ok_or_else(|| {
                    format!(
                        "\"{name}\" isn't a mouse button (left, right, middle, back, forward, wheel-up, wheel-down)"
                    )
                })?;
                if button.is_wheel() && (setup.invert || setup.pulse.is_some() || setup.toggle) {
                    return Err(
                        "a wheel step is a click per press: no invert, pulse or toggle".into(),
                    );
                }
                ActionKind::Mouse { setup, button }
            }
            (None, None) => unreachable!("checked above"),
        };
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind,
            when,
            press,
            preset: None,
            part: None,
            was_preset: None,
            shared: None,
        });
    }
    let device = VJoyId(to.vjoy.ok_or(
        "`to` needs `vjoy` (with an axis, button or hat), `key`, `mouse`, `macro` or `led`",
    )?);
    let target = control(to.axis, to.button, to.hat)
        .ok_or("`to` needs exactly one of axis, button or hat")?;

    if press != Press::Any && !matches!(target, Control::Button(_)) {
        return Err("`press` only applies to button actions and mode switches".into());
    }
    let kind = match target {
        Control::Axis(axis) => {
            let target = VJoyAxis { device, axis }.into();
            return axis_action(
                file,
                target,
                when,
                press,
                preset,
                has_axis_settings,
                has_button_settings,
            );
        }
        _ if preset.is_some() => return Err("`preset` only applies to axis actions".into()),
        Control::Button(_) if has_axis_only_settings => {
            return Err("range, deadzone and curve only apply to axis actions".into());
        }
        Control::Button(button) => ActionKind::Button {
            setup: button_setup(&file, press)?,
            target: VJoyButton { device, button },
        },
        _ if has_axis_settings || has_button_settings => {
            return Err(
                "range, deadzone, curve and invert only apply to axis actions, pulse and toggle to button actions"
                    .into(),
            );
        }
        Control::Hat(hat) => ActionKind::Hat {
            target: VJoyHat { device, hat },
        },
        // `control` never makes one: a vJoy target is an axis, a button or a hat.
        Control::Value(_) | Control::Number(_) | Control::Clicks(_) => {
            return Err("a vJoy target is an axis, a button or a hat".into());
        }
    };
    let was_preset = file.was_preset.clone();
    if was_preset.is_some() && (preset.is_some() || !matches!(kind, ActionKind::Axis { .. })) {
        return Err(
            "`was_preset` only goes on an axis action with its own setup (it names the deleted preset it \
             was copied from)"
                .into(),
        );
    }
    Ok(Action {
        enabled: file.enabled.unwrap_or(true),
        kind,
        when,
        press,
        preset,
        part: None,
        was_preset,
        shared: None,
    })
}

/// An axis action to a vJoy axis or a game's axis: its setup, a part (T1) or a preset, the same rules for both.
fn axis_action(
    file: FileAction,
    target: AxisTarget,
    when: crate::condition::Conditions,
    press: Press,
    preset: Option<crate::preset_store::PresetLink>,
    has_axis_settings: bool,
    has_button_settings: bool,
) -> Result<Action, String> {
    if has_button_settings {
        return Err("pulse and toggle only apply to button actions".into());
    }
    if preset.is_some() && has_axis_settings {
        return Err(
            "a preset is used as a whole: nothing next to `preset` (copy it to change it)".into(),
        );
    }
    // A part (T1) reads its slice as a one-sided axis: one-sided settings, while `range` still says how the whole axis
    // reads its %.
    if file.part.is_some() {
        let mut file = file;
        let range = file.range;
        file.range = Some(FileRange::OneSided);
        let mut setup = axis_setup(&file).map_err(|e| format!("a part of an axis: {e}"))?;
        if range != Some(FileRange::OneSided) {
            setup.range = AxisRange::Centered;
        }
        let [low, high] = file.part.unwrap_or_default().map(Travel);
        if !(low.is_valid() && high.is_valid() && low.0 < high.0) {
            return Err(
                "`part = [low, high]` in % of the axis's travel (0 at its low stop, 100 at its \
                 high one), low below high"
                    .into(),
            );
        }
        return Ok(Action {
            enabled: file.enabled.unwrap_or(true),
            kind: ActionKind::Axis { setup, target },
            when,
            press,
            preset: None,
            part: Some((low, high)),
            was_preset: None,
            shared: None,
        });
    }
    // A preset's setup comes when the profile is mounted (`preset::mount`).
    let setup = match preset {
        Some(_) => AxisSetup::default(),
        None => axis_setup(&file)?,
    };
    let was_preset = file.was_preset.clone();
    if was_preset.is_some() && preset.is_some() {
        return Err(
            "`was_preset` only goes on an axis action with its own setup (it names the deleted preset it \
             was copied from)"
                .into(),
        );
    }
    Ok(Action {
        enabled: file.enabled.unwrap_or(true),
        kind: ActionKind::Axis { setup, target },
        when,
        press,
        preset,
        part: None,
        was_preset,
        shared: None,
    })
}

/// A macro action's repeat (Q6): `repeat_ms`, and `repeat` saying what stops it.
fn repeat(file: &FileAction) -> Result<Option<Repeat>, String> {
    Ok(match (file.repeat_ms, file.repeat) {
        (None, None) => None,
        (None, Some(_)) => return Err("`repeat` needs `repeat_ms` (how often)".into()),
        (Some(time), stop) => {
            let every = time.own("repeat_ms", &crate::limits::REPEAT_EVERY_MS)?;
            let stop = match stop {
                None | Some(FileRepeat::Stop(FileRepeatStop::Toggle)) => RepeatStop::Toggle,
                Some(FileRepeat::Stop(FileRepeatStop::Held)) => RepeatStop::Held,
                Some(FileRepeat::Runs(0)) => {
                    return Err("`repeat` is a number of runs from 1".into());
                }
                Some(FileRepeat::Runs(n)) => RepeatStop::Runs(n),
            };
            Some(Repeat { every, stop })
        }
    })
}

/// A zone's range: on an axis or a game value `in = [low, high]` in % of the travel (device space, Z2: 0 at the low stop,
/// 100 at the high one, whatever the reading); on a game number `at_least` and / or `at_most` in its `unit`, with an
/// optional `margin`.
fn zone_range(
    zone: &super::FileZone,
) -> Result<(Travel, Travel, Option<crate::profile::NumberRange>), String> {
    if zone.unit.is_some() {
        if let Some(unit) = &zone.unit
            && crate::game::link::key(unit).is_err()
        {
            return Err(format!(
                "zone \"{}\": `unit` is a key word (1 to 64 of a-z 0-9 _ - .), as the add-on says it",
                zone.name
            ));
        }
        if zone.limits.is_some() || zone.range.is_some() {
            return Err(format!(
                "zone \"{}\": on a game number, `at_least` and / or `at_most` in its `unit` (no `in` or `range`)",
                zone.name
            ));
        }
        // Neither end: a zone with no range yet, never on (the zone panel's fresh zone).
        let number = crate::profile::NumberRange {
            low: zone.at_least,
            high: zone.at_most,
            margin: zone.margin,
        };
        if !number.is_valid() {
            return Err(format!(
                "zone \"{}\": `at_least` and / or `at_most` (the first below the second), `margin` 0 or more",
                zone.name
            ));
        }
        return Ok((Travel::LOW, Travel::HIGH, Some(number)));
    }
    if zone.at_least.is_some() || zone.at_most.is_some() || zone.margin.is_some() {
        return Err(format!(
            "zone \"{}\": `at_least`, `at_most` and `margin` are a game number's, with its `unit`",
            zone.name
        ));
    }
    let [low, high] = zone
        .limits
        .ok_or_else(|| format!("zone \"{}\": needs `in = [low, high]`", zone.name))?
        .map(Travel);
    if !(low.is_valid() && high.is_valid() && low.0 < high.0) {
        return Err(format!(
            "zone \"{}\": `in = [low, high]` in % of the axis's travel (0 at its low stop, 100 at its high \
             one), low below high",
            zone.name
        ));
    }
    Ok((low, high, None))
}
