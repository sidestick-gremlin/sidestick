//! Hold inputs' combination as recorded in the App signals tab (DESIGN.md "Our own title bar"): the pure rule, apart
//! from egui so it's tested anywhere.

/// A key pressed while recording, as `settings.toml` names it: Ctrl, Shift then Alt as held, then the key by its
/// QWERTY place (`key`: egui's name of the physical key, "A", "7", "F5"). Only a letter, a digit or F1 to F24, with
/// Ctrl or Alt (`HoldKey::parse`'s own rule). None for anything else.
pub fn combination(key: &str, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let fits = (key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()))
        || (key.starts_with('F') && key[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    if !fits {
        return None;
    }
    let mut text = String::new();
    for (on, part) in [(ctrl, "Ctrl+"), (shift, "Shift+"), (alt, "Alt+")] {
        if on {
            text.push_str(part);
        }
    }
    text.push_str(key);
    sidestick_core::hold_key::HoldKey::parse(&text)
        .ok()
        .map(|_| text)
}

#[cfg(test)]
mod tests {
    use super::combination;

    #[test]
    fn every_letter_digit_and_f_key_records_with_ctrl_or_alt() {
        let keys = ('A'..='Z')
            .chain('0'..='9')
            .map(String::from)
            .chain((1..=24).map(|n| format!("F{n}")));
        for key in keys {
            assert_eq!(
                combination(&key, true, true, false),
                Some(format!("Ctrl+Shift+{key}"))
            );
            assert_eq!(
                combination(&key, false, false, true),
                Some(format!("Alt+{key}"))
            );
        }
    }

    #[test]
    fn without_ctrl_or_alt_or_another_key_it_waits() {
        assert_eq!(combination("A", false, true, false), None);
        assert_eq!(combination("A", false, false, false), None);
        for key in ["Space", "Enter", "F25", "F0", "Escape", "Tab"] {
            assert_eq!(combination(key, true, false, false), None, "{key}");
        }
    }
}
