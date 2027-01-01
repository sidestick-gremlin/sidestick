//! The device view's words: inputs, outputs, how an action drives its output, summaries, zones, mode
//! switches, footnotes; from the translation files (`[device]` in `i18n/en.toml`).

use sidestick_core::brightness::Turn;
use sidestick_core::button::{Press, PulseOn};
use sidestick_core::input::{Axis, Control};
use sidestick_core::keys::MouseButton;
use sidestick_core::modifier::ModifierKind;

use crate::i18n::Words;
use crate::model::{
    ActionLine, CurveKind, Driver, How, InputLine, LedCalled, Piece, SteppedRole, SteppedTag,
    SwitchKind, SwitchLine, Target, ZoneBlock,
};

/// "X axis", "Button 3", "Hat 1".
pub fn input(w: &Words, control: Control) -> String {
    match control {
        Control::Axis(a) => w.get("device.input_axis", &[("axis", &axis(w, a))]),
        // A button's own count, never listed: the button.
        Control::Button(n) | Control::Clicks(n) => {
            w.get("device.input_button", &[("n", &n.to_string())])
        }
        Control::Hat(n) => w.get("device.input_hat", &[("n", &n.to_string())]),
        Control::Value(n) => w.get("device.input_value", &[("n", &n.to_string())]),
        Control::Number(n) => w.get("device.input_number", &[("n", &n.to_string())]),
    }
}

/// [`input`], a game input by its name ("hull", "gear is deployed": game telemetry 3b, PR 3).
pub fn input_at(
    w: &Words,
    games: &[crate::model::GameLine],
    at: sidestick_core::input::InputRef,
) -> String {
    match crate::game_lines::find(games, at) {
        Some(g) => crate::game_lines::name(w, g),
        None => input(w, at.control),
    }
}

pub fn axis(w: &Words, a: Axis) -> String {
    w.get(&format!("device.axis.{a:?}"), &[])
}

/// An output: "vJoy 1 X", "vJoy 1 button 5", "Key LCtrl+F1".
pub fn target(w: &Words, t: &Target) -> String {
    match t {
        Target::VJoyAxis(a) => w.get(
            "device.vjoy_axis",
            &[
                ("device", &a.device.0.to_string()),
                ("axis", &axis(w, a.axis)),
            ],
        ),
        Target::VJoyButton(b) => w.get(
            "device.vjoy_button",
            &[
                ("device", &b.device.0.to_string()),
                ("n", &b.button.to_string()),
            ],
        ),
        Target::VJoyHat(h) => w.get(
            "device.vjoy_hat",
            &[
                ("device", &h.device.0.to_string()),
                ("n", &h.hat.to_string()),
            ],
        ),
        Target::Key(keys) => w.get("device.key", &[("keys", keys)]),
        Target::Game { addon, command } => w.get(
            "device.game_command",
            &[("addon", addon), ("command", command)],
        ),
        Target::GameAxis { addon, axis } => {
            w.get("device.game_axis", &[("addon", addon), ("axis", axis)])
        }
        Target::Mouse(b) => w.get("device.mouse", &[("button", &mouse(w, *b))]),
        // "This key" on an input with no light of its own.
        Target::Led {
            led: LedCalled::ThisKey,
            part,
            ..
        } => w.get(crate::led_steps::this_key_word(*part), &[]),
        Target::Led {
            device,
            led,
            part,
            more,
        } => {
            let name = match led {
                LedCalled::Name(name) => name.clone(),
                LedCalled::Unnamed(led) => crate::led_steps::led_name(w, None, *led),
                LedCalled::ThisKey => String::new(),
            };
            let led = crate::led_steps::part_name(w, &name, *part);
            let more = more.to_string();
            let args = [("device", device.as_str()), ("led", &led), ("more", &more)];
            match more.as_str() {
                "0" => w.get("device.led", &args[..2]),
                _ => w.get("device.led_more", &args),
            }
        }
        Target::Macro {
            preset: Some(name), ..
        } => w.get("device.macro", &[("name", name)]),
        Target::Macro {
            preset: None,
            steps,
        } => w.count("device.macro_own", *steps, &[]),
        Target::Cycle => w.get("device.cycle", &[]),
        Target::Screen => w.get("screen.name", &[]),
        Target::Brightness(Turn::Up) => w.get("device.brightness_up", &[]),
        Target::Brightness(Turn::Down) => w.get("device.brightness_down", &[]),
        Target::SetAxis(set) => set.card(w),
    }
}

/// A cycle's rows in one line, "21 → 22 → G → Left click" (DESIGN.md "The cycle", its card): a vJoy button by its
/// number, a key by its name, a mouse button as a click.
pub fn cycle_rows(w: &Words, rows: &[crate::cycle_rows::RowWord]) -> String {
    use crate::cycle_rows::RowWord;
    // The rows all on one value, or setting one axis: its name once, then each row's ("FLAPS_SET: 0 % → 33 %").
    let of = |r: &RowWord| match r {
        RowWord::Value { name, .. } => Some((false, name.clone())),
        RowWord::Axis(set) => Some((true, set.axis.clone()?)),
        _ => None,
    };
    let shared = (rows.first().and_then(of))
        .filter(|n| rows.len() > 1 && rows.iter().all(|r| of(r).as_ref() == Some(n)));
    let each: Vec<String> = (rows.iter())
        .map(|r| match r {
            RowWord::Value { name, act, unit } => {
                let what = crate::value_form::row_words(w, unit.as_ref(), *act).unwrap_or_default();
                match shared.is_some() {
                    true => what,
                    false => format!("{name} {what}"),
                }
            }
            RowWord::Axis(set) if shared.is_some() => set.place(w),
            RowWord::Axis(set) => set.row(w),
            RowWord::VJoy(n) => n.to_string(),
            RowWord::Key(k) | RowWord::Command(k) => k.clone(),
            RowWord::Mouse(b) => w.get(&format!("device.cycle_click.{}", mouse_key(*b)), &[]),
        })
        .collect();
    let said = each.join(&w.get("device.cycle_then", &[]));
    match shared {
        Some((_, name)) => w.labeled(&name, &said),
        None => said,
    }
}

pub fn mouse(w: &Words, b: MouseButton) -> String {
    w.get(&format!("device.mouse_button.{}", mouse_key(b)), &[])
}

/// A mouse button's name in the words' keys.
fn mouse_key(b: MouseButton) -> &'static str {
    match b {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Back => "back",
        MouseButton::Forward => "forward",
        MouseButton::WheelUp => "wheel_up",
        MouseButton::WheelDown => "wheel_down",
    }
}

/// A number as short as it reads: "95", "2.5" ("2,5" in French).
pub(crate) fn number(w: &Words, x: f64) -> String {
    let s = w.number(x, 2);
    let decimal = w.get("number.decimal", &[]);
    match s.contains(decimal.as_str()) {
        true => (s.trim_end_matches('0').trim_end_matches(decimal.as_str())).to_string(),
        false => s,
    }
}

/// How an action drives its output, its quieter line: `expo 0.3, inverted`, `toggle, long press`,
/// `… with conditions` (DESIGN.md "Conditions in the stack": never spelled out).
pub fn how(w: &Words, a: &ActionLine) -> String {
    let mut parts: Vec<String> = Vec::new();
    match &a.how {
        How::Axis {
            curve,
            preset,
            invert,
            part,
            rest: _,
        } => {
            parts.push(match (preset, curve) {
                (Some(name), _) => w.get("device.how.preset", &[("name", name)]),
                (None, CurveKind::Linear) => w.get("device.how.linear", &[]),
                (None, CurveKind::Expo(k)) => {
                    let percent = ((k * 100.0).round() as i64).to_string();
                    w.get("device.how.expo", &[("percent", &percent)])
                }
                (None, CurveKind::Points(n)) => w.count("device.how.points", *n, &[]),
            });
            if *invert {
                parts.push(w.get("device.how.inverted", &[]));
            }
            if let Some((low, high)) = part {
                parts.push(w.get(
                    "device.how.part",
                    &[("low", &number(w, *low)), ("high", &number(w, *high))],
                ));
            }
        }
        How::Button { setup, press } => {
            let base = match (setup.toggle, setup.pulse.map(|p| p.on)) {
                (true, _) => "device.how.toggle",
                (false, Some(PulseOn::Press)) => "device.how.pulse_press",
                (false, Some(PulseOn::Release)) => "device.how.pulse_release",
                (false, Some(PulseOn::Both)) => "device.how.pulse_both",
                (false, None) => "device.how.held",
            };
            parts.push(w.get(base, &[]));
            if setup.invert {
                parts.push(w.get("device.how.inverted", &[]));
            }
            if let Some(p) = press_words(w, *press) {
                parts.push(p);
            }
        }
        How::Command {
            act,
            unit,
            setup,
            press,
            held,
        } => {
            use sidestick_core::game::command::SendOn;
            let number = crate::value_form::card_words(w, unit.as_ref(), *act);
            parts.push(number.unwrap_or_else(|| {
                w.get(
                    match (held, act.send_on()) {
                        // A held one: from the press to the release, never "when it's sent" (held commands, call 1).
                        (true, _) => "device.how.held",
                        (false, SendOn::On) => "device.how.send_on",
                        (false, SendOn::OnRelease) => "device.how.send_on_release",
                        (false, SendOn::OnAndOff) => "device.how.send_on_and_off",
                    },
                    &[],
                )
            }));
            // Not offered by its editor, shown when a profile has it written by hand.
            let extra = match (setup.toggle, setup.pulse.map(|p| p.on)) {
                (true, _) => Some("device.how.toggle"),
                (false, Some(PulseOn::Press)) => Some("device.how.pulse_press"),
                (false, Some(PulseOn::Release)) => Some("device.how.pulse_release"),
                (false, Some(PulseOn::Both)) => Some("device.how.pulse_both"),
                (false, None) => None,
            };
            parts.extend(extra.map(|k| w.get(k, &[])));
            if setup.invert {
                parts.push(w.get("device.how.inverted", &[]));
            }
            if let Some(p) = press_words(w, *press) {
                parts.push(p);
            }
        }
        // Unmoved, its line says so instead (`saturation.unmoved`).
        How::Saturation {
            max, by, preset, ..
        } => {
            parts.push(match preset {
                Some(name) => w.get("saturation.how_preset", &[("name", name)]),
                None => w.get("saturation.how", &[]),
            });
            if let Some(by) = by {
                parts.push(driver(w, by));
                parts.push(w.get("saturation.percent", &[("n", &max.to_string())]));
            }
            parts.extend(crate::screen_form::shown_on(w, &a.full));
        }
        How::Trim { max, by, invert } => {
            parts.push(w.get("trim.how", &[]));
            if let Some(by) = by {
                parts.push(driver(w, by));
                parts.push(w.get("saturation.percent", &[("n", &max.to_string())]));
            }
            if *invert {
                parts.push(w.get("device.how.inverted", &[]));
            }
            parts.extend(crate::screen_form::shown_on(w, &a.full));
        }
        How::Hat => parts.push(w.get("device.how.hat", &[])),
        How::Macro { repeat } => parts.push(w.get(
            if *repeat {
                "device.how.macro_repeat"
            } else {
                "device.how.macro_once"
            },
            &[],
        )),
        How::Cycle { rows, .. } => parts.push(cycle_rows(w, rows)),
        How::Screen { device, own, of } => {
            if let Some(s) = sidestick_core::screen::Screen::of(&a.full) {
                parts = crate::screen_form::line(w, s, device.as_deref(), *own, *of);
            }
        }
        How::SetAxis { press } => parts
            .push(press_words(w, *press).unwrap_or_else(|| w.get("device.editor.press_any", &[]))),
        How::Brightness { press } => {
            parts.push(w.get("device.how.brightness", &[]));
            parts.extend(press_words(w, *press));
        }
    }
    let mut line = parts.join(", ");
    if !a.enabled {
        line = w.get("device.how.disabled", &[("what", &line)]);
    }
    line
}

fn press_words(w: &Words, press: Press) -> Option<String> {
    match press {
        Press::Any => None,
        Press::Short(_) => Some(w.get("device.how.short", &[])),
        Press::Long(_) => Some(w.get("device.how.long", &[])),
    }
}

/// The mode switch line: "Mode → Missile (temporary)".
pub fn switch(w: &Words, s: &SwitchLine) -> String {
    let mode = s.mode.as_ref().map_or("", |m| m.name.as_str());
    let key = match s.kind {
        SwitchKind::Hard => "device.switch.hard",
        SwitchKind::Temporary => "device.switch.temporary",
        SwitchKind::Toggle => "device.switch.toggle",
        SwitchKind::Parent => "device.switch.parent",
    };
    let mut line = w.get(key, &[("mode", mode)]);
    if let Some(p) = press_words(w, s.press) {
        line = format!("{line}, {p}");
    }
    line
}

/// The one-line summary after an input's name: "vJoy 1 X + curve + 2 zones"; empty without a stack.
pub fn summary(w: &Words, line: &InputLine) -> String {
    let s = &line.summary;
    let mut parts: Vec<String> = s.main.iter().map(|t| target(w, t)).collect();
    for (piece, n) in &s.more {
        let key = match piece {
            Piece::Curves => "device.piece.curves",
            Piece::Axes => "device.piece.axes",
            Piece::Buttons => "device.piece.buttons",
            Piece::Hats => "device.piece.hats",
            Piece::Keys => "device.piece.keys",
            Piece::Mouse => "device.piece.mouse",
            Piece::Leds => "device.piece.leds",
            Piece::Macros => "device.piece.macros",
            Piece::Cycles => "device.piece.cycles",
            Piece::Brightness => "device.piece.brightness",
            Piece::AxesSet => "device.piece.axes_set",
            Piece::Commands => "device.piece.commands",
            Piece::GameAxes => "device.piece.game_axes",
            Piece::Zones => "device.piece.zones",
            Piece::Saturations => "device.piece.saturations",
            Piece::Trims => "device.piece.trims",
            Piece::Screens => "device.piece.screens",
        };
        parts.push(w.count(key, *n, &[]));
    }
    if let Some(sw) = &s.switch {
        parts.push(match &sw.mode {
            Some(m) => w.get("device.piece.switch", &[("mode", &m.name)]),
            None => w.get("device.piece.switch_parent", &[]),
        });
    }
    for kind in &line.moves {
        parts.push(match kind {
            ModifierKind::Saturation => w.get("saturation.of_others", &[]),
            ModifierKind::Trim => w.get("trim.of_others", &[]),
        });
    }
    parts.join(&w.get("device.plus", &[]))
}

/// A zone's heading: "Zone High" (its range is on its bar, right under it).
pub fn zone(w: &Words, z: &ZoneBlock) -> String {
    w.get("device.zone", &[("name", &z.name)])
}

/// What a button does to its axis, on its line: "Pitch trim, up".
pub fn stepped(w: &Words, tag: &SteppedTag) -> String {
    let word = match tag.role {
        SteppedRole::Up => "stepped.line_up",
        SteppedRole::Down => "stepped.line_down",
        SteppedRole::Reset => "stepped.line_reset",
    };
    w.get(word, &[("name", &tag.name)])
}

/// The same in its stack's header: "moves Pitch trim", "resets Pitch trim".
pub fn stepped_tag(w: &Words, tag: &SteppedTag) -> String {
    let word = match tag.role {
        SteppedRole::Up | SteppedRole::Down => "stepped.tag",
        SteppedRole::Reset => "stepped.tag_reset",
    };
    w.get(word, &[("name", &tag.name)])
}

/// Its buttons: "up Button 28 · down Button 27 · reset Button 21".
pub fn stepped_buttons(w: &Words, spec: &sidestick_core::stepped::SteppedSpec) -> String {
    let one = |word: &str, b: sidestick_core::input::InputRef| {
        w.get(word, &[("button", &input(w, b.control))])
    };
    let mut out = vec![
        one("stepped.is_up", spec.up),
        one("stepped.is_down", spec.down),
    ];
    out.extend(spec.reset.map(|r| one("stepped.is_reset", r)));
    out.join(" · ")
}

/// Another input driving an output, named: "VMAX throttle Y axis", "zone High", "merge Rudder".
pub fn driver(w: &Words, d: &Driver) -> String {
    match d {
        Driver::Input {
            device, control, ..
        } => w.get(
            "device.by_input",
            &[("device", device), ("input", &input(w, *control))],
        ),
        Driver::Zone(name) => w.get("device.by_zone", &[("name", name)]),
        Driver::Merge(name) => w.get("device.by_merge", &[("name", name)]),
        Driver::Stepped(name) => w.get("device.by_stepped", &[("name", name)]),
    }
}

/// The line for an output driven elsewhere too: "vJoy 1 X is also driven by VMAX throttle Y axis: …".
pub fn also(w: &Words, t: &Target, by: &[Driver]) -> String {
    also_as(w, "device.also", t, by)
}

/// The same, worded by `key`: `device.also` (the profile's order decides), `device.never` (this one never counts),
/// `device.wins` (this one always wins).
pub fn also_as(w: &Words, key: &str, t: &Target, by: &[Driver]) -> String {
    let by: Vec<String> = by.iter().map(|d| driver(w, d)).collect();
    w.get(key, &[("target", &target(w, t)), ("by", &w.list(&by))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModeRef, Summary};
    use sidestick_core::button::{ButtonSetup, Pulse};
    use sidestick_core::led::Color;
    use sidestick_core::output::{VJoyAxis, VJoyButton, VJoyHat, VJoyId};
    use sidestick_core::profile::ModeId;

    /// The words built from a name while running (an axis, a mouse button): every one is in English, never a raw key
    /// (the source scan can't see them).
    #[test]
    fn every_axis_and_mouse_button_has_its_word() {
        use sidestick_core::input::Axis;
        use sidestick_core::keys::MouseButton;
        let w = Words::english();
        for a in Axis::ALL {
            assert!(!axis(&w, a).starts_with("device."), "{a:?}");
        }
        for b in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
            MouseButton::WheelUp,
            MouseButton::WheelDown,
        ] {
            assert!(!mouse(&w, b).starts_with("device."), "{b:?}");
        }
    }

    /// No text falls back to its key: every one used here is in the English file.
    fn worded(s: &str) {
        assert!(!s.contains("device."), "a key without its text: {s}");
    }

    #[test]
    fn every_device_view_text_is_in_english() {
        let w = Words::english();
        for a in Axis::ALL {
            worded(&input(&w, Control::Axis(a)));
        }
        worded(&input(&w, Control::Button(3)));
        worded(&input(&w, Control::Hat(1)));
        let x = Target::VJoyAxis(VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        });
        assert_eq!(target(&w, &x), "vJoy 1 X");
        // A Loupedeck's key with no name: its button's, never the address in the file.
        let key = Target::Led {
            device: "Deck".into(),
            led: LedCalled::Unnamed("key:9".parse().unwrap()),
            part: sidestick_core::led::KeyPart::Ring,
            more: 0,
        };
        assert_eq!(target(&w, &key), "Deck LED Button 9: ring");
        let mut targets = vec![
            x.clone(),
            Target::VJoyButton(VJoyButton {
                device: VJoyId(1),
                button: 5,
            }),
            Target::VJoyHat(VJoyHat {
                device: VJoyId(1),
                hat: 1,
            }),
            Target::Key("LCtrl+F1".into()),
            Target::Led {
                device: "WarBRD".into(),
                led: LedCalled::Name("1".into()),
                part: Default::default(),
                more: 0,
            },
            Target::Led {
                device: "WarBRD".into(),
                led: LedCalled::Name("1".into()),
                part: Default::default(),
                more: 2,
            },
            Target::Macro {
                preset: Some("Gear".into()),
                steps: 2,
            },
            Target::Macro {
                preset: None,
                steps: 6,
            },
            Target::Cycle,
            Target::Brightness(Turn::Up),
            Target::Brightness(Turn::Down),
            Target::Game {
                addon: "MSFS".into(),
                command: "Toggle the gear".into(),
            },
            Target::GameAxis {
                addon: "MSFS".into(),
                axis: "Throttle".into(),
            },
        ];
        for b in [
            MouseButton::Left,
            MouseButton::Right,
            MouseButton::Middle,
            MouseButton::Back,
            MouseButton::Forward,
            MouseButton::WheelUp,
            MouseButton::WheelDown,
        ] {
            targets.push(Target::Mouse(b));
        }
        for t in &targets {
            worded(&target(&w, t));
        }
        let line = |how: How| ActionLine {
            index: 0,
            full: sidestick_core::profile::Action::new(
                sidestick_core::profile::ActionKind::Switch(
                    sidestick_core::profile::Switch::Parent,
                ),
            ),
            how,
            enabled: false,
            warning: None,
            driven_by: None,
            shared: None,
        };
        let axis_line = line(How::Axis {
            curve: CurveKind::Expo(0.3),
            preset: None,
            invert: true,
            part: Some((0.0, 50.0)),
            rest: Default::default(),
        });
        assert_eq!(
            how(&w, &axis_line),
            "soft center 30 %, inverted, part 0 to 50 % (off)"
        );
        for curve in [CurveKind::Linear, CurveKind::Points(4)] {
            worded(&how(
                &w,
                &line(How::Axis {
                    curve,
                    preset: Some("Soft".into()),
                    invert: false,
                    part: None,
                    rest: Default::default(),
                }),
            ));
        }
        for (toggle, pulse) in [
            (true, None),
            (false, None),
            (false, Some(PulseOn::Press)),
            (false, Some(PulseOn::Release)),
            (false, Some(PulseOn::Both)),
        ] {
            for press in [Press::Any, Press::Short(None), Press::Long(None)] {
                worded(&how(
                    &w,
                    &line(How::Button {
                        setup: ButtonSetup {
                            invert: true,
                            toggle,
                            pulse: pulse.map(|on| Pulse { on, length: None }),
                        },
                        press,
                    }),
                ));
            }
        }
        // A game command: each "Sends", a hand-written toggle shown too.
        for send in [
            sidestick_core::game::command::SendOn::On,
            sidestick_core::game::command::SendOn::OnRelease,
            sidestick_core::game::command::SendOn::OnAndOff,
        ] {
            let text = how(
                &w,
                &line(How::Command {
                    act: sidestick_core::game::value::Act::Send(send),
                    unit: None,
                    setup: ButtonSetup {
                        toggle: true,
                        ..ButtonSetup::default()
                    },
                    press: Press::Long(None),
                    held: false,
                }),
            );
            assert!(text.starts_with("on "), "{text}");
            worded(&text);
        }
        let held = how(
            &w,
            &line(How::Command {
                act: sidestick_core::game::value::Act::Send(
                    sidestick_core::game::command::SendOn::OnAndOff,
                ),
                unit: None,
                setup: ButtonSetup::default(),
                press: Press::Any,
                held: true,
            }),
        );
        assert!(
            held.starts_with("held"),
            "a held command never says when it's sent: {held}"
        );
        worded(&how(&w, &line(How::Hat)));
        for (by, preset) in [
            (None, None),
            (
                Some(Driver::Stepped("Strength".into())),
                Some("Strong".to_string()),
            ),
        ] {
            worded(&how(
                &w,
                &line(How::Saturation {
                    max: 30,
                    by,
                    preset,
                    linked: 1,
                }),
            ));
        }
        worded(&how(&w, &line(How::Macro { repeat: true })));
        worded(&how(&w, &line(How::Macro { repeat: false })));
        // A cycle's rows: each kind, the arrow between them.
        let rows = how(
            &w,
            &line(How::Cycle {
                rows: vec![
                    crate::cycle_rows::RowWord::VJoy(21),
                    crate::cycle_rows::RowWord::Key("G".into()),
                    crate::cycle_rows::RowWord::Mouse(MouseButton::Left),
                ],
                sets: Vec::new(),
            }),
        );
        worded(&rows);
        assert!(
            rows.starts_with("21 \u{2192} G \u{2192} Left click"),
            "{rows}"
        );
        let missile = ModeRef {
            id: ModeId(2),
            key: sidestick_core::profile::ItemId(2),
            name: "Missile".into(),
            color: Color::OFF,
        };
        for kind in [
            SwitchKind::Hard,
            SwitchKind::Temporary,
            SwitchKind::Toggle,
            SwitchKind::Parent,
        ] {
            worded(&switch(
                &w,
                &SwitchLine {
                    action: 0,
                    full: sidestick_core::profile::Action::new(
                        sidestick_core::profile::ActionKind::Switch(
                            sidestick_core::profile::Switch::Parent,
                        ),
                    ),
                    enabled: true,
                    kind,
                    mode: (kind != SwitchKind::Parent).then(|| missile.clone()),
                    press: Press::Long(None),
                },
            ));
        }
        let summary_line = InputLine {
            control: Control::Axis(Axis::X),
            from: None,
            merge: None,
            stepped: None,
            gone: false,
            ignored: false,
            moves: vec![ModifierKind::Saturation],
            summary: Summary {
                main: Some(x.clone()),
                more: vec![
                    (Piece::Curves, 1),
                    (Piece::Axes, 2),
                    (Piece::Buttons, 1),
                    (Piece::Hats, 1),
                    (Piece::Keys, 2),
                    (Piece::Mouse, 1),
                    (Piece::Leds, 3),
                    (Piece::Macros, 1),
                    (Piece::Cycles, 2),
                    (Piece::Brightness, 2),
                    (Piece::Commands, 2),
                    (Piece::Zones, 2),
                    (Piece::Saturations, 1),
                ],
                switch: Some(SwitchLine {
                    action: 0,
                    full: sidestick_core::profile::Action::new(
                        sidestick_core::profile::ActionKind::Switch(
                            sidestick_core::profile::Switch::Parent,
                        ),
                    ),
                    enabled: true,
                    kind: SwitchKind::Parent,
                    mode: None,
                    press: Press::Any,
                }),
            },
        };
        let s = summary(&w, &summary_line);
        worded(&s);
        assert!(s.starts_with("vJoy 1 X + curve + 2 axes"), "{s}");
        worded(&zone(
            &w,
            &ZoneBlock {
                action: 0,
                zone: 0,
                enabled: true,
                one_sided: false,
                reading: None,
                used_by: 0,
                uses: Vec::new(),
                modes: vec!["Default".into()],
                name: "High".into(),
                low: 95.0,
                high: 100.0,
                when: Default::default(),
                from: None,
                blocks: Vec::new(),
                number: None,
            },
        ));
        let footnote = also(
            &w,
            &x,
            &[
                Driver::Input {
                    device: "VMAX throttle".into(),
                    color: sidestick_core::profile::MODE_PALETTE[1],
                    control: Control::Axis(Axis::Y),
                },
                Driver::Zone("Low".into()),
                Driver::Merge("Brakes".into()),
            ],
        );
        worded(&footnote);
        assert!(
            footnote.starts_with("vJoy 1 X is also driven by VMAX throttle Y axis"),
            "{footnote}"
        );
        for key in [
            "device.home",
            "device.modes",
            "device.devices",
            "device.no_profile",
            "device.no_inputs",
            "device.nothing",
            "device.crumb",
            "device.from",
        ] {
            assert!(w.keys().any(|k| k == key), "{key} missing");
        }
    }
}
