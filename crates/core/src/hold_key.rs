//! Hold inputs' key combination (DESIGN.md "Hold inputs"): `Ctrl+Shift+A` by default, set in
//! `settings.toml` (`[gui] hold_key`). A letter or a digit names a key **by its place on a QWERTY keyboard**, so the
//! same fingers press it on every layout (A is Q on AZERTY); the app shows the user's own letter. Platform-free: the
//! app registers it with Windows.

use crate::keys::{Key, NamedKey};

/// The default combination.
pub const DEFAULT: &str = "Ctrl+Shift+A";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldKey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub key: KeyAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAt {
    /// A letter or digit key, by its scan code (set 1): where it sits, whatever is printed on it.
    Position(u16),
    /// A key that's the same on every layout (F1…F24, the arrows…).
    Named(NamedKey),
}

/// QWERTY's letter and digit rows, by scan code (set 1).
const ROWS: [(u16, &str); 4] = [
    (0x02, "1234567890"),
    (0x10, "QWERTYUIOP"),
    (0x1E, "ASDFGHJKL"),
    (0x2C, "ZXCVBNM"),
];

/// A letter or digit's scan code on QWERTY.
fn qwerty(c: char) -> Option<u16> {
    let c = c.to_ascii_uppercase();
    ROWS.iter()
        .find_map(|(first, row)| row.chars().position(|k| k == c).map(|i| first + i as u16))
}

impl HoldKey {
    /// `Ctrl+Shift+A`, `Alt+F10`… (case doesn't matter). Ctrl, Alt or Win is needed: a global combination of Shift
    /// and a letter alone would take that letter from every app.
    pub fn parse(text: &str) -> Result<HoldKey, String> {
        let mut combo = HoldKey {
            ctrl: false,
            shift: false,
            alt: false,
            win: false,
            key: KeyAt::Position(0),
        };
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (last, modifiers) = parts
            .split_last()
            .filter(|(last, _)| !last.is_empty())
            .ok_or_else(|| format!("hold_key \"{text}\": no key"))?;
        for m in modifiers {
            let flag = match m.to_ascii_lowercase().as_str() {
                "ctrl" => &mut combo.ctrl,
                "shift" => &mut combo.shift,
                "alt" => &mut combo.alt,
                "win" => &mut combo.win,
                _ => {
                    return Err(format!(
                        "hold_key \"{text}\": \"{m}\" isn't Ctrl, Shift, Alt or Win"
                    ));
                }
            };
            *flag = true;
        }
        if !(combo.ctrl || combo.alt || combo.win) {
            return Err(format!("hold_key \"{text}\": needs Ctrl, Alt or Win"));
        }
        let mut chars = last.chars();
        combo.key = match (chars.next(), chars.next()) {
            (Some(c), None) => KeyAt::Position(qwerty(c).ok_or_else(|| {
                format!("hold_key \"{text}\": \"{last}\" isn't a letter or a digit")
            })?),
            _ => match Key::parse(last) {
                Some(Key::Named(named)) if !named.is_modifier() => KeyAt::Named(named),
                _ => return Err(format!("hold_key \"{text}\": \"{last}\" isn't a key")),
            },
        };
        Ok(combo)
    }

    /// The modifiers as written ("Ctrl+Shift+"), for showing with the user's own key name.
    pub fn modifiers(&self) -> String {
        let mut s = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl+"),
            (self.shift, "Shift+"),
            (self.alt, "Alt+"),
            (self.win, "Win+"),
        ] {
            if on {
                s.push_str(name);
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_places_on_qwerty() {
        let k = HoldKey::parse(DEFAULT).unwrap();
        assert!(k.ctrl && k.shift && !k.alt && !k.win);
        assert_eq!(k.key, KeyAt::Position(0x1E));
        assert_eq!(
            HoldKey::parse("ctrl+alt+q").unwrap().key,
            KeyAt::Position(0x10)
        );
        assert_eq!(
            HoldKey::parse("Ctrl+Shift+M").unwrap().key,
            KeyAt::Position(0x32)
        );
        assert_eq!(HoldKey::parse("Ctrl+1").unwrap().key, KeyAt::Position(0x02));
        assert_eq!(HoldKey::parse("Ctrl+0").unwrap().key, KeyAt::Position(0x0B));
        assert_eq!(
            HoldKey::parse("Alt+F10").unwrap().key,
            KeyAt::Named(NamedKey::F(10))
        );
        assert_eq!(HoldKey::parse(DEFAULT).unwrap().modifiers(), "Ctrl+Shift+");
    }

    #[test]
    fn unsafe_or_wrong_combinations_are_refused() {
        for bad in [
            "A",
            "Shift+A",
            "Ctrl+",
            "Ctrl+Shift",
            "Hyper+A",
            "Ctrl+é",
            "Ctrl+LShift",
            "",
        ] {
            assert!(HoldKey::parse(bad).is_err(), "{bad}");
        }
    }
}
