//! **Temporary, to delete two public versions after the one that brings the Screen's light** (0.9.2 is the last without it).
//!
//! The Screen action as SideStick 0.9.2 wrote it, turned into today's as the file is read (DESIGN.md "The Screen action"): so a
//! profile made there still loads. It's written in today's form at its next save.
//! To take it out: delete this file, its `mod old_screen;`, the one call to [`update`] and the test
//! `an_old_while_held_text_follows_its_zone_or_state` (`eval/tests/screens.rs`). With it go an LED list's old wait on the game
//! (`FileOldLedWait`, its field and its match in `actions::led_lines`) and the test
//! `an_led_lists_old_wait_on_the_game_is_a_plain_one` (`waits/tests.rs`). The old form is then refused, each part with what to
//! write instead (`actions::screen`, whose tests stay).

use super::{FileAction, FileBlink, FileLedLine, FileLedRef, FileScreenAgain};
use crate::input::InputRef;
use crate::profile::zone_of;

/// An old key's background becomes its light, blinking if it did. Its text's color and its conditions go: the text is black or white, a
/// Screen is there as long as its stack runs. A strip's background stays. One with anything of today's isn't old: left as it is.
/// "While held" on a zone or a game's state (`input`), where 0.9.2 started them: its text becomes the second one, there while that's on,
/// over an empty first (the key's number, a strip's bar). Gone on a button, whose second text turns at each press.
pub(super) fn update(action: &mut FileAction, input: InputRef) {
    let Some(s) = &mut action.screen else {
        return;
    };
    if s.leds.is_some() || s.again.is_some() || s.led_preset.is_some() || s.was_preset.is_some() {
        return;
    }
    let blink = s.blink.take();
    let held = s.held.take().and_then(|h| h.as_bool()) == Some(true);
    s.color = None;
    let strip = s.on.as_ref().is_some_and(|on| on.strip.is_some());
    if !strip && let Some(color) = s.background.take() {
        s.leds = Some(vec![FileLedLine {
            targets: Some(vec![FileLedRef {
                device: None,
                led: None,
                group: None,
                all: None,
                this_key: Some(true.into()),
            }]),
            color: Some(color),
            sequence: None,
            blink: match blink.as_ref().and_then(toml::Value::as_str) {
                Some("slow") => Some(FileBlink::Slow),
                Some("fast") => Some(FileBlink::Fast),
                _ => None,
            },
            blink_ms: None,
            blink_off: None,
            wait_ms: None,
            wait: None,
        }]);
    }
    let follows = zone_of(input).is_some() || input.device.is_game();
    if held
        && follows
        && let Some(text) = &mut s.text
    {
        s.again = Some(FileScreenAgain {
            text: std::mem::take(text),
            picture: None,
            leds: s.leds.take(),
        });
    }
    (action.when, action.when_any) = Default::default();
    (action.light, action.light_preset, action.light_was_preset) = (None, None, None);
}

#[cfg(test)]
mod tests {
    use crate::config::{parse_profile, write_profile};

    /// Every part 0.9.2's window wrote loads, and is written as today's.
    #[test]
    fn an_old_screen_loads_and_is_written_as_todays() {
        const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";
        let key = format!("on = {{ device = \"{DECK}\", button = 12 }}");
        let strip = format!("on = {{ device = \"{DECK}\", strip = \"left\", part = \"top\" }}");
        let lit = |rest: &str| {
            format!("leds = [{{ targets = [{{ this_key = true }}], color = \"blue\"{rest} }}]")
        };
        let when = "\nwhen = [{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = 2 }]";
        for (old, today) in [
            (
                format!(
                    "{key}, text = \"Gear\", color = \"yellow\", background = \"blue\", blink = \"fast\", held = true }}{when}"
                ),
                format!("{key}, text = \"Gear\", {} }}", lit(", blink = \"fast\"")),
            ),
            (
                format!("{key}, text = \"Gear\", background = \"blue\" }}"),
                format!("{key}, text = \"Gear\", {} }}", lit("")),
            ),
            (
                format!("{key}, text = \"Gear\", color = \"red\", blink = \"slow\" }}"),
                format!("{key}, text = \"Gear\" }}"),
            ),
            (
                format!(
                    "{strip}, text = \"Gear\", color = \"red\", background = \"blue\", held = true }}"
                ),
                format!("{strip}, text = \"Gear\", background = \"blue\" }}"),
            ),
            (
                "text = \"Gear\", held = true }".to_string(),
                "text = \"Gear\" }".to_string(),
            ),
        ] {
            let text = format!(
                "format = 2\n[profile]\nname = \"Old\"\n[[stack]]\nfrom = {{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = 1 }}\n\
                 [[stack.action]]\nscreen = {{ {old}\n"
            );
            let p = parse_profile(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
            assert!(p.validate().is_empty(), "{:?}", p.validate());
            let written = write_profile(&p);
            assert!(
                written.contains(&format!("screen = {{ {today}")),
                "{written}"
            );
            assert!(!written.contains("when"), "{written}");
            assert_eq!(parse_profile(&written).unwrap(), p);
        }
    }
}
