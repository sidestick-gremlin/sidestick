//! The key editor's keyboard, its pure part (DESIGN.md "Keyboard and mouse", "Picking the keys"; sketch
//! [gui/key-editor.html](../../../docs/gui/key-editor.html)): where each key sits, what it's labeled on the user's
//! layout, what a click or the real keys pick. Tested anywhere; the drawing is [`crate::key_editor`], the layout's
//! reading [`crate::key_layout`] (Windows).

use std::collections::BTreeMap;

use sidestick_core::keys::{Key, KeyCombo, NamedKey};

/// The board's size in key widths: the 75% keyboard, with "Numpad and more", and its height.
pub const COMPACT_UNITS: f32 = 16.0;
pub const MORE_UNITS: f32 = 20.5;
pub const HEIGHT_UNITS: f32 = 6.25;

/// The keyboard's shape (EDGE_CASES K7): Windows tells the layout, not the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    /// The European one: the key between left Shift and Z, the tall Enter.
    #[default]
    Iso,
    /// The US one: a long left Shift, a wide Enter, the backslash key above it.
    Ansi,
}

impl Shape {
    /// ISO for every layout except the US ones (K7). `klid`: Windows' layout name, 8 hex digits, its last four the
    /// language ("00000409" US, "00020409" US-International, "00010409" Dvorak, "0000040C" French).
    pub fn of_layout(klid: &str) -> Shape {
        if klid.len() == 8 && klid[4..].eq_ignore_ascii_case("0409") {
            Shape::Ansi
        } else {
            Shape::Iso
        }
    }
}

/// What a key of the board is: the same on every layout, or the key at this scan code, whatever it types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cap {
    Named(NamedKey),
    Printed(u16),
}

/// A key's place, in key widths from the board's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub cap: Cap,
    /// Shown only with "Numpad and more" (the keys a 75% keyboard leaves out).
    pub extra: bool,
}

/// What a printed key types on the layout read at the start (K2): alone and with Shift. A dead key gives its own
/// character (K8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Printed {
    pub plain: Option<char>,
    pub shifted: Option<char>,
}

/// The layout as read once at the start, shared by the editor and the engine.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Its name as Windows says it ("French"), for the line under the keyboard.
    pub name: String,
    pub shape: Shape,
    /// By scan code.
    pub printed: BTreeMap<u16, Printed>,
    /// The right Alt is AltGr (it types characters with the other keys).
    pub altgr: bool,
    /// What the numpad's decimal key types (`,` on a French keyboard).
    pub decimal: Option<char>,
}

impl Layout {
    /// A plain US layout, for the tests and when Windows can't be read.
    pub fn us() -> Layout {
        let rows: [(&str, &str, u16); 4] = [
            ("`1234567890-=", "~!@#$%^&*()_+", 0x29),
            ("qwertyuiop[]\\", "QWERTYUIOP{}|", 0x10),
            ("asdfghjkl;'", "ASDFGHJKL:\"", 0x1E),
            ("zxcvbnm,./", "ZXCVBNM<>?", 0x2C),
        ];
        let mut printed = BTreeMap::new();
        for (plain, shifted, first) in rows {
            for (i, (p, s)) in plain.chars().zip(shifted.chars()).enumerate() {
                let mut sc = first + i as u16;
                // The top row: the backquote (0x29), then 1 (0x02) onwards; the backslash is 0x2B.
                if first == 0x29 && i > 0 {
                    sc = 0x01 + i as u16;
                }
                if p == '\\' {
                    sc = 0x2B;
                }
                printed.insert(
                    sc,
                    Printed {
                        plain: Some(p),
                        shifted: Some(s),
                    },
                );
            }
        }
        Layout {
            name: "US".into(),
            shape: Shape::Ansi,
            printed,
            altgr: false,
            decimal: Some('.'),
        }
    }
}

/// How a key is labeled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Label {
    /// A named key's word, an `en.toml` key.
    Word(&'static str),
    /// F1 … F12.
    F(u8),
    /// The signs printed on it: one, or the Shift one above the plain one.
    Signs { top: Option<char>, bottom: char },
    /// Nothing on this layout.
    Blank,
}

/// One key of the board, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardKey {
    pub spot: Spot,
    /// The key a click picks; None: not a key on this layout (grayed).
    pub key: Option<Key>,
    pub label: Label,
}

/// The key a printed key is in a profile: the digit or the letter it types, with or without Shift (AZERTY's `&` key
/// is "1", as the engine finds it again), else its own character, else its Shift one.
pub fn printed_key(p: Printed) -> Option<Key> {
    let both = [p.plain, p.shifted];
    let pick = both
        .iter()
        .flatten()
        .find(|c| c.is_ascii_digit())
        .or_else(|| both.iter().flatten().find(|c| c.is_alphabetic()))
        .or(p.plain.as_ref())
        .or(p.shifted.as_ref())
        .copied()?;
    if pick.is_control() || pick.is_whitespace() {
        return None;
    }
    Some(Key::Char(pick.to_lowercase().next().unwrap_or(pick)))
}

/// A printed key's signs: a letter as its capital, else the Shift sign above the plain one (as on the keycap).
fn signs(p: Printed) -> Label {
    let shown = |c: Option<char>| c.filter(|c| !c.is_control() && !c.is_whitespace());
    match (shown(p.plain), shown(p.shifted)) {
        (Some(a), s)
            if a.is_alphabetic() && s.is_none_or(|s| a.to_uppercase().eq(s.to_uppercase())) =>
        {
            Label::Signs {
                top: None,
                bottom: a.to_uppercase().next().unwrap_or(a),
            }
        }
        (Some(a), Some(s)) if s != a => Label::Signs {
            top: Some(s),
            bottom: a,
        },
        (Some(a), _) => Label::Signs {
            top: None,
            bottom: a,
        },
        (None, Some(s)) => Label::Signs {
            top: None,
            bottom: s,
        },
        (None, None) => Label::Blank,
    }
}

/// A named key's word in `en.toml` (the same names everywhere, K2), or its F number.
fn named_label(k: NamedKey, layout: &Layout) -> Label {
    use NamedKey::*;
    let word = match k {
        F(n) => return Label::F(n),
        Num(n) => {
            return Label::Signs {
                top: None,
                bottom: char::from_digit(u32::from(n), 10).unwrap_or('?'),
            };
        }
        NumPlus => return sign('+'),
        NumMinus => return sign('-'),
        NumMultiply => return sign('*'),
        NumDivide => return sign('/'),
        NumDecimal => return sign(layout.decimal.unwrap_or('.')),
        Escape => "key_editor.cap_esc",
        PrintScreen => "key_editor.cap_print_screen",
        Delete => "key_editor.cap_delete",
        Backspace => "key_editor.cap_backspace",
        Home => "key_editor.cap_home",
        Tab => "key_editor.cap_tab",
        Enter => "key_editor.cap_enter",
        PageUp => "key_editor.cap_page_up",
        CapsLock => "key_editor.cap_caps_lock",
        PageDown => "key_editor.cap_page_down",
        LShift => "key_editor.cap_lshift",
        RShift => "key_editor.cap_rshift",
        Up => "key_editor.cap_up",
        End => "key_editor.cap_end",
        LCtrl => "key_editor.cap_lctrl",
        LWin => "key_editor.cap_lwin",
        LAlt => "key_editor.cap_lalt",
        Space => "key_editor.cap_space",
        RAlt if layout.altgr => "key_editor.cap_altgr",
        RAlt => "key_editor.cap_ralt",
        RWin => "key_editor.cap_rwin",
        RCtrl => "key_editor.cap_rctrl",
        Left => "key_editor.cap_left",
        Down => "key_editor.cap_down",
        Right => "key_editor.cap_right",
        Insert => "key_editor.cap_insert",
        ScrollLock => "key_editor.cap_scroll_lock",
        Pause => "key_editor.cap_pause",
        Menu => "key_editor.cap_menu",
        NumLock => "key_editor.cap_num_lock",
        NumEnter => "key_editor.cap_num_enter",
    };
    Label::Word(word)
}

fn sign(c: char) -> Label {
    Label::Signs {
        top: None,
        bottom: c,
    }
}

/// Every key's place on a board of this shape, "Numpad and more" included (marked `extra`).
pub fn spots(shape: Shape) -> Vec<Spot> {
    use NamedKey::*;
    let mut all = Vec::new();
    let mut extra = false;
    let mut add = |x: f32, y: f32, w: f32, h: f32, cap: Cap, extra: bool| {
        all.push(Spot {
            x,
            y,
            w,
            h,
            cap,
            extra,
        })
    };
    let n = Cap::Named;
    let iso = shape == Shape::Iso;
    // The function row.
    add(0.0, 0.0, 1.0, 1.0, n(Escape), extra);
    for i in 0..12u8 {
        let x = 1.25 + f32::from(i) + 0.25 * f32::from(i / 4);
        add(x, 0.0, 1.0, 1.0, n(F(i + 1)), extra);
    }
    add(13.75, 0.0, 1.0, 1.0, n(PrintScreen), extra);
    add(15.0, 0.0, 1.0, 1.0, n(Delete), extra);
    // The number row: the key left of 1 (0x29), then 1 to = (0x02 to 0x0D).
    let y = 1.25;
    add(0.0, y, 1.0, 1.0, Cap::Printed(0x29), extra);
    for i in 0..12u16 {
        add(
            1.0 + f32::from(i),
            y,
            1.0,
            1.0,
            Cap::Printed(0x02 + i),
            extra,
        );
    }
    add(13.0, y, 2.0, 1.0, n(Backspace), extra);
    add(15.0, y, 1.0, 1.0, n(Home), extra);
    // The top letter row (0x10 to 0x1B), ANSI's backslash key at its end, ISO's tall Enter.
    let y = 2.25;
    add(0.0, y, 1.5, 1.0, n(Tab), extra);
    for i in 0..12u16 {
        add(
            1.5 + f32::from(i),
            y,
            1.0,
            1.0,
            Cap::Printed(0x10 + i),
            extra,
        );
    }
    if iso {
        add(13.75, y, 1.25, 2.0, n(Enter), extra);
    } else {
        add(13.5, y, 1.5, 1.0, Cap::Printed(0x2B), extra);
    }
    add(15.0, y, 1.0, 1.0, n(PageUp), extra);
    // The home row (0x1E to 0x28), ISO's key left of Enter (0x2B), ANSI's wide Enter.
    let y = 3.25;
    add(0.0, y, 1.75, 1.0, n(CapsLock), extra);
    for i in 0..11u16 {
        add(
            1.75 + f32::from(i),
            y,
            1.0,
            1.0,
            Cap::Printed(0x1E + i),
            extra,
        );
    }
    if iso {
        add(12.75, y, 1.0, 1.0, Cap::Printed(0x2B), extra);
    } else {
        add(12.75, y, 2.25, 1.0, n(Enter), extra);
    }
    add(15.0, y, 1.0, 1.0, n(PageDown), extra);
    // The bottom letter row (0x2C to 0x35), ISO's key between left Shift and Z (0x56).
    let y = 4.25;
    if iso {
        add(0.0, y, 1.25, 1.0, n(LShift), extra);
        add(1.25, y, 1.0, 1.0, Cap::Printed(0x56), extra);
    } else {
        add(0.0, y, 2.25, 1.0, n(LShift), extra);
    }
    for i in 0..10u16 {
        add(
            2.25 + f32::from(i),
            y,
            1.0,
            1.0,
            Cap::Printed(0x2C + i),
            extra,
        );
    }
    add(12.25, y, 1.75, 1.0, n(RShift), extra);
    add(14.0, y, 1.0, 1.0, n(Up), extra);
    add(15.0, y, 1.0, 1.0, n(End), extra);
    // The space row.
    let y = 5.25;
    add(0.0, y, 1.25, 1.0, n(LCtrl), extra);
    add(1.25, y, 1.25, 1.0, n(LWin), extra);
    add(2.5, y, 1.25, 1.0, n(LAlt), extra);
    add(3.75, y, 6.25, 1.0, n(Space), extra);
    add(10.0, y, 1.0, 1.0, n(RAlt), extra);
    add(11.0, y, 1.0, 1.0, n(RWin), extra);
    add(12.0, y, 1.0, 1.0, n(RCtrl), extra);
    add(13.0, y, 1.0, 1.0, n(Left), extra);
    add(14.0, y, 1.0, 1.0, n(Down), extra);
    add(15.0, y, 1.0, 1.0, n(Right), extra);
    // Numpad and more: what a 75% keyboard leaves out.
    extra = true;
    add(16.5, 0.0, 1.0, 1.0, n(Insert), extra);
    add(17.5, 0.0, 1.0, 1.0, n(ScrollLock), extra);
    add(18.5, 0.0, 1.0, 1.0, n(Pause), extra);
    add(19.5, 0.0, 1.0, 1.0, n(Menu), extra);
    add(16.5, 1.25, 1.0, 1.0, n(NumLock), extra);
    add(17.5, 1.25, 1.0, 1.0, n(NumDivide), extra);
    add(18.5, 1.25, 1.0, 1.0, n(NumMultiply), extra);
    add(19.5, 1.25, 1.0, 1.0, n(NumMinus), extra);
    for (d, x, y) in [
        (7, 16.5, 2.25),
        (8, 17.5, 2.25),
        (9, 18.5, 2.25),
        (4, 16.5, 3.25),
        (5, 17.5, 3.25),
        (6, 18.5, 3.25),
        (1, 16.5, 4.25),
        (2, 17.5, 4.25),
        (3, 18.5, 4.25),
    ] {
        add(x, y, 1.0, 1.0, n(Num(d)), extra);
    }
    add(19.5, 2.25, 1.0, 2.0, n(NumPlus), extra);
    add(16.5, 5.25, 2.0, 1.0, n(Num(0)), extra);
    add(18.5, 5.25, 1.0, 1.0, n(NumDecimal), extra);
    add(19.5, 4.25, 1.0, 2.0, n(NumEnter), extra);
    all
}

/// The board on this layout: every key with what it picks and its label. A printed key typing the same as one
/// before it is grayed (the engine would find the first one).
pub fn board(layout: &Layout) -> Vec<BoardKey> {
    let mut seen: Vec<Key> = Vec::new();
    spots(layout.shape)
        .into_iter()
        .map(|spot| {
            let (key, label) = match spot.cap {
                Cap::Named(k) => (Some(Key::Named(k)), named_label(k, layout)),
                Cap::Printed(sc) => {
                    let p = layout.printed.get(&sc).copied().unwrap_or_default();
                    let key = printed_key(p).filter(|k| !seen.contains(k));
                    let label = if key.is_some() {
                        signs(p)
                    } else {
                        Label::Blank
                    };
                    (key, label)
                }
            };
            if let Some(k) = key {
                seen.push(k);
            }
            BoardKey { spot, key, label }
        })
        .collect()
}

/// Whether "Numpad and more" must be open for these keys (it opens by itself for them).
pub fn needs_more(board: &[BoardKey], keys: &[Key]) -> bool {
    board
        .iter()
        .any(|b| b.spot.extra && b.key.is_some_and(|k| keys.contains(&k)))
}

/// The keys picked: up to two modifiers in the order picked, then the key. A combination from a file with more
/// stays as it is until a click changes it (opening an editor never changes a file by itself).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    mods: Vec<Key>,
    main: Vec<Key>,
}

/// Modifiers a pick holds at most.
pub const MAX_MODIFIERS: usize = 2;

impl Pick {
    pub fn of(combo: &KeyCombo) -> Pick {
        let (mods, main) = combo.keys().iter().partition(|k| k.is_modifier());
        Pick { mods, main }
    }

    /// A click on a key: a modifier is added or taken away (a third one pushes out the oldest); any other key takes
    /// the key's place, or goes when it's the key already.
    pub fn click(&mut self, key: Key) {
        if key.is_modifier() {
            if let Some(i) = self.mods.iter().position(|&m| m == key) {
                self.mods.remove(i);
            } else {
                self.mods.push(key);
                while self.mods.len() > MAX_MODIFIERS {
                    self.mods.remove(0);
                }
            }
        } else if self.main == [key] {
            self.main.clear();
        } else {
            self.main = vec![key];
        }
    }

    pub fn clear(&mut self) {
        *self = Pick::default();
    }

    pub fn has(&self, key: Key) -> bool {
        self.mods.contains(&key) || self.main.contains(&key)
    }

    /// Its keys, modifiers first.
    pub fn keys(&self) -> Vec<Key> {
        self.mods.iter().chain(&self.main).copied().collect()
    }

    /// As the action's keys; None while nothing is picked (the action keeps the keys it had).
    pub fn combo(&self) -> Option<KeyCombo> {
        KeyCombo::from_keys(self.keys())
    }
}

/// The real keyboard while the key editor is in front and the app is Off: the keys held light up; once
/// they're all let go, they're the pick, as clicks would make it. Windows' key state read each frame, no hook (the macro
/// editor's Record reads it the same way).
#[derive(Debug, Clone, Default)]
pub struct RealKeys {
    /// Held when the editor opened (the Enter or the click that opened it): they count once let go.
    at_open: Vec<Key>,
    held: Vec<Key>,
    /// Every key that went down since the last pick, in order.
    went: Vec<Key>,
    /// The layout has AltGr: Windows presses a left Ctrl with it, never read then.
    altgr: bool,
}

impl RealKeys {
    pub fn new(down: &[Key], altgr: bool) -> RealKeys {
        RealKeys {
            at_open: down.to_vec(),
            altgr,
            ..RealKeys::default()
        }
    }

    /// Each frame with the keys down, those the board has. Esc and the Win keys keep their usual job, and so does
    /// F4 with Alt: they're never read here (a click picks them). A pick when the last key is let go.
    pub fn update(&mut self, down: &[Key]) -> Option<Pick> {
        use NamedKey::*;
        self.at_open.retain(|k| down.contains(k));
        let alt = down.contains(&Key::Named(LAlt)) || down.contains(&Key::Named(RAlt));
        let alt_gr = self.altgr && down.contains(&Key::Named(RAlt));
        if alt_gr {
            self.went.retain(|k| *k != Key::Named(LCtrl));
        }
        self.held = down
            .iter()
            .copied()
            .filter(|k| !self.at_open.contains(k))
            .filter(|k| !(alt_gr && *k == Key::Named(LCtrl)))
            .filter(|k| {
                !matches!(k, Key::Named(Escape | LWin | RWin)) && !(alt && *k == Key::Named(F(4)))
            })
            .collect();
        for &k in &self.held {
            if !self.went.contains(&k) {
                self.went.push(k);
            }
        }
        if !self.held.is_empty() || self.went.is_empty() {
            return None;
        }
        let went = std::mem::take(&mut self.went);
        let mut pick = Pick::default();
        for k in went.iter().filter(|k| k.is_modifier()) {
            pick.click(*k);
        }
        if let Some(&k) = went.iter().rev().find(|k| !k.is_modifier()) {
            pick.click(k);
        }
        Some(pick)
    }

    /// The keys lit now.
    pub fn lit(&self) -> &[Key] {
        &self.held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LCTRL: Key = Key::Named(NamedKey::LCtrl);
    const LSHIFT: Key = Key::Named(NamedKey::LShift);
    const LALT: Key = Key::Named(NamedKey::LAlt);
    const F1: Key = Key::Named(NamedKey::F(1));
    const F4: Key = Key::Named(NamedKey::F(4));

    fn azerty() -> Layout {
        let mut printed = BTreeMap::new();
        let mut put = |sc, plain, shifted| {
            printed.insert(
                sc,
                Printed {
                    plain: Some(plain),
                    shifted,
                },
            );
        };
        put(0x29, '²', None);
        put(0x02, '&', Some('1'));
        put(0x03, 'é', Some('2'));
        put(0x10, 'a', Some('A'));
        put(0x1A, '^', Some('¨'));
        put(0x28, 'ù', Some('%'));
        put(0x56, '<', Some('>'));
        put(0x32, ',', Some('?'));
        Layout {
            name: "French".into(),
            shape: Shape::Iso,
            printed,
            altgr: true,
            decimal: Some(','),
        }
    }

    fn key_at(board: &[BoardKey], sc: u16) -> &BoardKey {
        board
            .iter()
            .find(|b| b.spot.cap == Cap::Printed(sc))
            .expect("on the board")
    }

    #[test]
    fn the_us_layouts_are_ansi_the_rest_iso() {
        assert_eq!(Shape::of_layout("00000409"), Shape::Ansi);
        assert_eq!(
            Shape::of_layout("00020409"),
            Shape::Ansi,
            "US-International"
        );
        assert_eq!(Shape::of_layout("0000040C"), Shape::Iso, "French");
        assert_eq!(Shape::of_layout("00000809"), Shape::Iso, "UK");
        assert_eq!(Shape::of_layout(""), Shape::Iso);
    }

    #[test]
    fn a_click_stores_the_digit_or_letter_the_key_types() {
        let p = |plain, shifted| printed_key(Printed { plain, shifted });
        assert_eq!(p(Some('&'), Some('1')), Some(Key::Char('1')), "AZERTY's 1");
        assert_eq!(
            p(Some('é'), Some('2')),
            Some(Key::Char('2')),
            "the digit first"
        );
        assert_eq!(p(Some('a'), Some('A')), Some(Key::Char('a')));
        assert_eq!(p(Some('ù'), Some('%')), Some(Key::Char('ù')));
        assert_eq!(
            p(Some(')'), Some('°')),
            Some(Key::Char(')')),
            "its own character"
        );
        assert_eq!(
            p(Some('^'), Some('¨')),
            Some(Key::Char('^')),
            "a dead key's own (K8)"
        );
        assert_eq!(p(None, Some('|')), Some(Key::Char('|')));
        assert_eq!(p(None, None), None);
        assert_eq!(p(Some(' '), None), None);
    }

    #[test]
    fn labels_show_the_keycaps_signs() {
        let board = board(&azerty());
        assert_eq!(
            key_at(&board, 0x02).label,
            Label::Signs {
                top: Some('1'),
                bottom: '&'
            }
        );
        assert_eq!(
            key_at(&board, 0x10).label,
            Label::Signs {
                top: None,
                bottom: 'A'
            }
        );
        assert_eq!(
            key_at(&board, 0x29).label,
            Label::Signs {
                top: None,
                bottom: '²'
            }
        );
        let altgr = board
            .iter()
            .find(|b| b.key == Some(Key::Named(NamedKey::RAlt)))
            .unwrap();
        assert_eq!(altgr.label, Label::Word("key_editor.cap_altgr"));
        let decimal = board
            .iter()
            .find(|b| b.key == Some(Key::Named(NamedKey::NumDecimal)))
            .unwrap();
        assert_eq!(decimal.label, sign(','));
        // A key the layout doesn't fill: blank, nothing picked.
        let blank = key_at(&board, 0x11);
        assert_eq!((blank.key, &blank.label), (None, &Label::Blank));
    }

    #[test]
    fn the_shapes_differ_by_their_keys() {
        let iso = spots(Shape::Iso);
        let ansi = spots(Shape::Ansi);
        assert!(iso.iter().any(|s| s.cap == Cap::Printed(0x56)));
        assert!(!ansi.iter().any(|s| s.cap == Cap::Printed(0x56)));
        let enter = |s: &[Spot]| {
            *s.iter()
                .find(|s| s.cap == Cap::Named(NamedKey::Enter))
                .unwrap()
        };
        assert_eq!(enter(&iso).h, 2.0, "ISO's tall Enter");
        assert_eq!(enter(&ansi).h, 1.0);
        // Nothing overlaps, nothing leaves the board.
        for spots in [&iso, &ansi] {
            for (i, a) in spots.iter().enumerate() {
                assert!(
                    a.x + a.w <= MORE_UNITS && a.y + a.h <= HEIGHT_UNITS,
                    "{a:?}"
                );
                assert!(a.extra || a.x + a.w <= COMPACT_UNITS, "{a:?} in the 75%");
                for b in &spots[i + 1..] {
                    let apart = a.x + a.w <= b.x
                        || b.x + b.w <= a.x
                        || a.y + a.h <= b.y
                        || b.y + b.h <= a.y;
                    assert!(apart, "{a:?} and {b:?}");
                }
            }
        }
        // Every key a 75% board has once, "Numpad and more" the rest.
        let us = board(&Layout::us());
        let keys: Vec<Key> = us.iter().filter_map(|b| b.key).collect();
        assert_eq!(keys.len(), 83 + 21, "ANSI: 83 keys and 21 more");
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), keys.len());
        assert!(needs_more(&us, &[Key::Named(NamedKey::Num(5))]));
        assert!(!needs_more(&us, &[F1]));
    }

    #[test]
    fn the_same_character_twice_is_picked_on_its_first_key() {
        let mut layout = Layout::us();
        layout.shape = Shape::Iso;
        layout.printed.insert(
            0x56,
            Printed {
                plain: Some('\\'),
                shifted: Some('|'),
            },
        );
        let board = board(&layout);
        assert_eq!(key_at(&board, 0x2B).key, Some(Key::Char('\\')));
        assert_eq!(key_at(&board, 0x56).key, None, "grayed");
    }

    #[test]
    fn clicks_pick_a_key_and_two_modifiers_at_most() {
        let mut pick = Pick::default();
        assert_eq!(pick.combo(), None);
        pick.click(LCTRL);
        assert_eq!(
            pick.combo().unwrap().to_string(),
            "LCtrl",
            "a modifier alone"
        );
        pick.click(F1);
        pick.click(LSHIFT);
        assert_eq!(pick.combo().unwrap().to_string(), "LCtrl+LShift+F1");
        pick.click(LALT);
        assert_eq!(
            pick.combo().unwrap().to_string(),
            "LShift+LAlt+F1",
            "the oldest modifier pushed out"
        );
        pick.click(Key::Char('a'));
        assert_eq!(
            pick.combo().unwrap().to_string(),
            "LShift+LAlt+A",
            "the key replaced"
        );
        pick.click(LSHIFT);
        pick.click(Key::Char('a'));
        assert_eq!(pick.combo().unwrap().to_string(), "LAlt");
        pick.clear();
        assert_eq!(pick.combo(), None);
    }

    #[test]
    fn a_combination_from_a_file_is_kept_until_clicked() {
        let combo = KeyCombo::parse("LCtrl+LShift+LAlt+F1").unwrap();
        let pick = Pick::of(&combo);
        assert_eq!(pick.combo(), Some(combo));
        assert!(pick.has(LALT) && pick.has(F1));
    }

    #[test]
    fn real_keys_pick_once_all_are_let_go() {
        let mut real = RealKeys::new(&[], false);
        assert_eq!(real.update(&[LCTRL]), None);
        assert_eq!(real.lit(), [LCTRL]);
        assert_eq!(real.update(&[LCTRL, F1]), None);
        assert_eq!(real.update(&[F1]), None, "F1 still down");
        let pick = real.update(&[]).expect("all let go");
        assert_eq!(pick.combo().unwrap().to_string(), "LCtrl+F1");
        assert!(real.lit().is_empty());
        assert_eq!(real.update(&[]), None, "one pick per press");
    }

    #[test]
    fn real_keys_leave_esc_the_win_keys_and_alt_f4_alone() {
        let mut real = RealKeys::new(&[], false);
        real.update(&[Key::Named(NamedKey::Escape)]);
        assert!(real.lit().is_empty());
        assert_eq!(real.update(&[]), None);
        real.update(&[LALT, F4]);
        assert_eq!(real.lit(), [LALT]);
        let pick = real.update(&[]).unwrap();
        assert_eq!(pick.combo().unwrap().to_string(), "LAlt");
        real.update(&[F4]);
        assert_eq!(real.update(&[]).unwrap().combo().unwrap().to_string(), "F4");
    }

    #[test]
    fn a_key_held_at_opening_counts_once_pressed_again() {
        let enter = Key::Named(NamedKey::Enter);
        let mut real = RealKeys::new(&[enter], false);
        assert!(real.update(&[enter]).is_none() && real.lit().is_empty());
        assert_eq!(real.update(&[]), None);
        real.update(&[enter]);
        assert_eq!(
            real.update(&[]).unwrap().combo().unwrap().to_string(),
            "Enter"
        );
    }

    #[test]
    fn real_keys_keep_two_modifiers_and_the_last_key() {
        let mut real = RealKeys::new(&[], false);
        real.update(&[LCTRL, LSHIFT, LALT, Key::Char('a')]);
        real.update(&[LCTRL, LSHIFT, LALT, Key::Char('b')]);
        let pick = real.update(&[]).unwrap();
        assert_eq!(pick.combo().unwrap().to_string(), "LShift+LAlt+B");
    }

    #[test]
    fn altgr_is_one_key_not_ctrl_and_alt() {
        let ralt = Key::Named(NamedKey::RAlt);
        let mut real = RealKeys::new(&[], true);
        real.update(&[LCTRL, ralt]);
        assert_eq!(real.lit(), [ralt], "Windows' own left Ctrl left out");
        assert_eq!(
            real.update(&[]).unwrap().combo().unwrap().to_string(),
            "RAlt"
        );
        let mut real = RealKeys::new(&[], false);
        real.update(&[LCTRL, ralt]);
        assert_eq!(
            real.update(&[]).unwrap().combo().unwrap().to_string(),
            "LCtrl+RAlt",
            "no AltGr: both"
        );
    }
}
