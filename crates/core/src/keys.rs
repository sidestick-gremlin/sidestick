//! Keyboard and mouse outputs (DESIGN.md "Keyboard and mouse, as built"), by name. Platform-free: the app turns
//! names into scan codes with the user's keyboard layout, so `"A"` is the key printed A on *their* keyboard.

use std::fmt;

/// One keyboard key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// A key that's the same on every layout (F1, Ctrl, the numpad, the arrows…).
    Named(NamedKey),
    /// The key with this character printed on it (unshifted), on the user's keyboard layout. Letters are kept
    /// lower case.
    Char(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NamedKey {
    /// F1 … F24.
    F(u8),
    LCtrl,
    RCtrl,
    LShift,
    RShift,
    LAlt,
    RAlt,
    LWin,
    RWin,
    Menu,
    Space,
    Enter,
    Escape,
    Tab,
    Backspace,
    CapsLock,
    NumLock,
    ScrollLock,
    PrintScreen,
    Pause,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    /// Num0 … Num9.
    Num(u8),
    NumPlus,
    NumMinus,
    NumMultiply,
    NumDivide,
    NumDecimal,
    NumEnter,
}

/// The names in files, first one written back; the others are accepted too. Case doesn't matter.
const NAMES: &[(NamedKey, &[&str])] = &[
    (NamedKey::LCtrl, &["LCtrl", "Ctrl", "Control", "LControl"]),
    (NamedKey::RCtrl, &["RCtrl", "RControl"]),
    (NamedKey::LShift, &["LShift", "Shift"]),
    (NamedKey::RShift, &["RShift"]),
    (NamedKey::LAlt, &["LAlt", "Alt"]),
    (NamedKey::RAlt, &["RAlt", "AltGr"]),
    (NamedKey::LWin, &["LWin", "Win"]),
    (NamedKey::RWin, &["RWin"]),
    (NamedKey::Menu, &["Menu", "Apps"]),
    (NamedKey::Space, &["Space"]),
    (NamedKey::Enter, &["Enter", "Return"]),
    (NamedKey::Escape, &["Esc", "Escape"]),
    (NamedKey::Tab, &["Tab"]),
    (NamedKey::Backspace, &["Backspace"]),
    (NamedKey::CapsLock, &["CapsLock"]),
    (NamedKey::NumLock, &["NumLock"]),
    (NamedKey::ScrollLock, &["ScrollLock"]),
    (NamedKey::PrintScreen, &["PrintScreen", "PrtSc"]),
    (NamedKey::Pause, &["Pause"]),
    (NamedKey::Insert, &["Insert", "Ins"]),
    (NamedKey::Delete, &["Delete", "Del"]),
    (NamedKey::Home, &["Home"]),
    (NamedKey::End, &["End"]),
    (NamedKey::PageUp, &["PageUp", "PgUp"]),
    (NamedKey::PageDown, &["PageDown", "PgDn"]),
    (NamedKey::Up, &["Up"]),
    (NamedKey::Down, &["Down"]),
    (NamedKey::Left, &["Left"]),
    (NamedKey::Right, &["Right"]),
    (NamedKey::NumPlus, &["NumPlus", "NumAdd"]),
    (NamedKey::NumMinus, &["NumMinus", "NumSubtract"]),
    (NamedKey::NumMultiply, &["NumMultiply", "NumStar"]),
    (NamedKey::NumDivide, &["NumDivide", "NumSlash"]),
    (NamedKey::NumDecimal, &["NumDecimal", "NumDot"]),
    (NamedKey::NumEnter, &["NumEnter"]),
];

impl NamedKey {
    /// Ctrl, Shift, Alt, Win: pressed first and released last in a combination.
    pub fn is_modifier(self) -> bool {
        use NamedKey::*;
        matches!(
            self,
            LCtrl | RCtrl | LShift | RShift | LAlt | RAlt | LWin | RWin
        )
    }
}

impl Key {
    /// The key of a Windows virtual-key code, for the key recorder: the named keys, the digits and the letters (as on
    /// the layout, like a typed name); None for the rest (the recorder asks Windows for their character).
    pub fn from_vk(vk: u8) -> Option<Key> {
        use NamedKey::*;
        let named = match vk {
            0x08 => Backspace,
            0x09 => Tab,
            0x0D => Enter,
            0x13 => Pause,
            0x14 => CapsLock,
            0x1B => Escape,
            0x20 => Space,
            0x21 => PageUp,
            0x22 => PageDown,
            0x23 => End,
            0x24 => Home,
            0x25 => Left,
            0x26 => Up,
            0x27 => Right,
            0x28 => Down,
            0x2C => PrintScreen,
            0x2D => Insert,
            0x2E => Delete,
            0x30..=0x39 => return Some(Key::Char(char::from(vk))),
            0x41..=0x5A => return Some(Key::Char(char::from(vk).to_ascii_lowercase())),
            0x5B => LWin,
            0x5C => RWin,
            0x5D => Menu,
            0x60..=0x69 => Num(vk - 0x60),
            0x6A => NumMultiply,
            0x6B => NumPlus,
            0x6D => NumMinus,
            0x6E => NumDecimal,
            0x6F => NumDivide,
            0x70..=0x87 => F(vk - 0x6F),
            0x90 => NumLock,
            0x91 => ScrollLock,
            0xA0 => LShift,
            0xA1 => RShift,
            0xA2 => LCtrl,
            0xA3 => RCtrl,
            0xA4 => LAlt,
            0xA5 => RAlt,
            _ => return None,
        };
        Some(Key::Named(named))
    }

    pub fn is_modifier(self) -> bool {
        matches!(self, Key::Named(k) if k.is_modifier())
    }

    /// A key by its name in a file: a named key (`F1`, `Ctrl`, `Num5`…), `Plus` for the `+` key, or one
    /// character (the key printed with it).
    pub fn parse(name: &str) -> Option<Key> {
        let lower = name.to_lowercase();
        for (key, names) in NAMES {
            if names.iter().any(|n| n.to_lowercase() == lower) {
                return Some(Key::Named(*key));
            }
        }
        let number = |prefix: &str, max: u8| {
            lower
                .strip_prefix(prefix)
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|&n| (1..=max).contains(&n) || (prefix == "num" && n == 0))
        };
        if let Some(n) = number("f", 24) {
            return Some(Key::Named(NamedKey::F(n)));
        }
        if let Some(n) = number("num", 9) {
            return Some(Key::Named(NamedKey::Num(n)));
        }
        if lower == "plus" {
            return Some(Key::Char('+'));
        }
        let mut chars = lower.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if !c.is_whitespace() && c != '+' => Some(Key::Char(c)),
            _ => None,
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Named(NamedKey::F(n)) => write!(f, "F{n}"),
            Key::Named(NamedKey::Num(n)) => write!(f, "Num{n}"),
            Key::Named(k) => {
                let name = NAMES
                    .iter()
                    .find(|(key, _)| key == k)
                    .map_or("?", |(_, names)| names[0]);
                f.write_str(name)
            }
            Key::Char('+') => f.write_str("Plus"),
            Key::Char(c) => write!(f, "{}", c.to_uppercase()),
        }
    }
}

/// A key or a combination: `"F1"`, `"LCtrl+F1"`. Its keys go down in order, modifiers first, and up the other
/// way round.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyCombo(Vec<Key>);

impl KeyCombo {
    /// The keys pressed, in the order they went down, as a combination (modifiers first, each key once); None when
    /// there's none (the key recorder: a user presses a key rather than typing its name).
    pub fn from_keys(keys: impl IntoIterator<Item = Key>) -> Option<KeyCombo> {
        let mut all: Vec<Key> = Vec::new();
        for key in keys {
            if !all.contains(&key) {
                all.push(key);
            }
        }
        all.sort_by_key(|k| !k.is_modifier());
        (!all.is_empty()).then_some(KeyCombo(all))
    }

    pub fn parse(text: &str) -> Result<KeyCombo, String> {
        let mut keys = Vec::new();
        for part in text.split('+') {
            let part = part.trim();
            let key = Key::parse(part).ok_or_else(|| {
                if part.is_empty() {
                    format!("\"{text}\": a key is missing (`Plus` is the + key)")
                } else {
                    format!("\"{part}\" isn't a key (F1, Ctrl, Num5, Space, a letter…)")
                }
            })?;
            if keys.contains(&key) {
                return Err(format!("\"{text}\": {key} twice"));
            }
            keys.push(key);
        }
        // Modifiers first, the rest as written.
        keys.sort_by_key(|k| !k.is_modifier());
        Ok(KeyCombo(keys))
    }

    pub fn keys(&self) -> &[Key] {
        &self.0
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<String> = self.0.iter().map(ToString::to_string).collect();
        f.write_str(&names.join("+"))
    }
}

/// A mouse button, or one step of the wheel (a click per press, it has no "held").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    /// The side buttons.
    Back,
    Forward,
    WheelUp,
    WheelDown,
}

const MOUSE_NAMES: &[(MouseButton, &str)] = &[
    (MouseButton::Left, "left"),
    (MouseButton::Right, "right"),
    (MouseButton::Middle, "middle"),
    (MouseButton::Back, "back"),
    (MouseButton::Forward, "forward"),
    (MouseButton::WheelUp, "wheel-up"),
    (MouseButton::WheelDown, "wheel-down"),
];

impl MouseButton {
    pub fn parse(name: &str) -> Option<MouseButton> {
        let lower = name.to_lowercase();
        MOUSE_NAMES
            .iter()
            .find(|(_, n)| *n == lower)
            .map(|(b, _)| *b)
    }

    pub fn name(self) -> &'static str {
        MOUSE_NAMES
            .iter()
            .find(|(b, _)| *b == self)
            .map_or("?", |(_, n)| n)
    }

    pub fn is_wheel(self) -> bool {
        matches!(self, MouseButton::WheelUp | MouseButton::WheelDown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_keys_read_as_their_names() {
        let k = |vk| Key::from_vk(vk).map(|k| k.to_string());
        assert_eq!(k(0xA2).as_deref(), Some("LCtrl"));
        assert_eq!(k(0xA5).as_deref(), Some("RAlt"));
        assert_eq!(k(0x7C).as_deref(), Some("F13"));
        assert_eq!(k(0x87).as_deref(), Some("F24"));
        assert_eq!(k(0x65).as_deref(), Some("Num5"));
        assert_eq!(k(0x41).as_deref(), Some("A"));
        assert_eq!(k(0x10), None, "Shift without its side: never recorded");
        let combo = KeyCombo::from_keys([
            Key::Named(NamedKey::F(1)),
            Key::Named(NamedKey::LCtrl),
            Key::Named(NamedKey::F(1)),
        ])
        .unwrap();
        assert_eq!(combo.to_string(), "LCtrl+F1");
        assert_eq!(KeyCombo::parse("LCtrl+F1").unwrap(), combo);
        assert_eq!(
            KeyCombo::from_keys([Key::Named(NamedKey::RShift)])
                .unwrap()
                .to_string(),
            "RShift",
            "a modifier alone is a key press"
        );
        assert_eq!(KeyCombo::from_keys([]), None);
    }

    #[test]
    fn keys_by_name_and_by_character() {
        assert_eq!(Key::parse("f1"), Some(Key::Named(NamedKey::F(1))));
        assert_eq!(Key::parse("Ctrl"), Some(Key::Named(NamedKey::LCtrl)));
        assert_eq!(Key::parse("NUM0"), Some(Key::Named(NamedKey::Num(0))));
        assert_eq!(Key::parse("A"), Some(Key::Char('a')));
        assert_eq!(Key::parse("é"), Some(Key::Char('é')));
        assert_eq!(Key::parse("plus"), Some(Key::Char('+')));
        assert_eq!(Key::parse("F25"), None);
        assert_eq!(Key::parse("Banana"), None);
        assert_eq!(Key::Char('a').to_string(), "A");
        assert_eq!(Key::Named(NamedKey::LCtrl).to_string(), "LCtrl");
    }

    #[test]
    fn combinations_put_modifiers_first() {
        let combo = KeyCombo::parse("F1 + Shift + Ctrl").unwrap();
        assert_eq!(combo.to_string(), "LShift+LCtrl+F1");
        assert_eq!(
            KeyCombo::parse("Ctrl+Plus").unwrap().to_string(),
            "LCtrl+Plus"
        );
        assert!(
            KeyCombo::parse("Ctrl+")
                .unwrap_err()
                .contains("a key is missing")
        );
        assert!(KeyCombo::parse("Ctrl+Ctrl").unwrap_err().contains("twice"));
        assert!(
            KeyCombo::parse("Ctrl+Banana")
                .unwrap_err()
                .contains("isn't a key")
        );
    }

    #[test]
    fn mouse_buttons_by_name() {
        assert_eq!(MouseButton::parse("Left"), Some(MouseButton::Left));
        assert_eq!(MouseButton::parse("wheel-up"), Some(MouseButton::WheelUp));
        assert!(MouseButton::WheelDown.is_wheel());
        assert_eq!(MouseButton::parse("nope"), None);
    }
}
