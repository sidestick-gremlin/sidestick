//! Keyboard and mouse output (DESIGN.md "Keyboard and mouse, as built"): `SendInput`, the same way a keyboard
//! macro tool does it. Nothing is read or hooked (good citizen rule): we only send.
//!
//! Keys go as scan codes (what games read), letters and symbols found on the user's keyboard layout. Held keys
//! are tracked, so a combination shared by two actions stays down while either holds it, modifiers go down
//! first and up last, and everything held is released when output isn't allowed (the game lost the focus) or
//! the backend is dropped.

use std::collections::{BTreeMap, BTreeSet};

use sidestick_core::eval::Outputs;
use sidestick_core::keys::{Key, KeyCombo, MouseButton, NamedKey};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC_EX,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, MapVirtualKeyExW, SendInput, VIRTUAL_KEY,
    VK_PAUSE, VkKeyScanExW,
};

/// One physical key: a scan code (set 1), extended when it has the E0 prefix. Pause has no usable scan code: it
/// goes as its virtual key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ScanCode {
    pub code: u16,
    pub extended: bool,
    pub modifier: bool,
}

/// The keyboard layout Windows had when the app started, read once (the first call) and kept: the key editor labels
/// its keys with it and the engine finds the scan codes on it, so both agree (DESIGN.md "Picking the keys"). A layout
/// switched later (Win+Space) changes neither until the app starts again.
pub fn start_layout() -> HKL {
    static LAYOUT: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    // SAFETY: a plain call, the calling thread's own layout.
    let raw = *LAYOUT.get_or_init(|| unsafe { GetKeyboardLayout(0) }.0 as isize);
    HKL(raw as *mut core::ffi::c_void)
}

/// Finds the scan code of every key the profiles use, on the layout read at the start ([`start_layout`]). A character the layout
/// doesn't have is an error, with its name.
pub fn resolve<'a>(combos: impl IntoIterator<Item = &'a KeyCombo>) -> Result<Resolved, String> {
    let layout = start_layout();
    let mut keys = BTreeMap::new();
    for combo in combos {
        for &key in combo.keys() {
            if let std::collections::btree_map::Entry::Vacant(e) = keys.entry(key) {
                e.insert(scan_code(key, layout)?);
            }
        }
    }
    Ok(Resolved { keys })
}

/// The scan codes of the keys the profiles use.
#[derive(Debug, Clone, Default)]
pub struct Resolved {
    keys: BTreeMap<Key, ScanCode>,
}

fn scan_code(key: Key, layout: HKL) -> Result<ScanCode, String> {
    let modifier = key.is_modifier();
    let named = |code: u16, extended: bool| ScanCode {
        code,
        extended,
        modifier,
    };
    use NamedKey::*;
    Ok(match key {
        Key::Named(k) => match k {
            F(n @ 1..=10) => named(0x3A + u16::from(n), false),
            F(11) => named(0x57, false),
            F(12) => named(0x58, false),
            F(n @ 13..=23) => named(0x64 + u16::from(n - 13), false),
            F(24) => named(0x76, false),
            F(_) => return Err(format!("{key}: no such key")),
            LCtrl => named(0x1D, false),
            RCtrl => named(0x1D, true),
            LShift => named(0x2A, false),
            RShift => named(0x36, false),
            LAlt => named(0x38, false),
            RAlt => named(0x38, true),
            LWin => named(0x5B, true),
            RWin => named(0x5C, true),
            Menu => named(0x5D, true),
            Space => named(0x39, false),
            Enter => named(0x1C, false),
            NumEnter => named(0x1C, true),
            Escape => named(0x01, false),
            Tab => named(0x0F, false),
            Backspace => named(0x0E, false),
            CapsLock => named(0x3A, false),
            NumLock => named(0x45, false),
            ScrollLock => named(0x46, false),
            PrintScreen => named(0x37, true),
            // No plain scan code: sent as the virtual key (code 0 marks it).
            Pause => named(0, false),
            Insert => named(0x52, true),
            Delete => named(0x53, true),
            Home => named(0x47, true),
            End => named(0x4F, true),
            PageUp => named(0x49, true),
            PageDown => named(0x51, true),
            Up => named(0x48, true),
            Down => named(0x50, true),
            Left => named(0x4B, true),
            Right => named(0x4D, true),
            Num(n) => named(
                [0x52, 0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49][usize::from(n.min(9))],
                false,
            ),
            NumPlus => named(0x4E, false),
            NumMinus => named(0x4A, false),
            NumMultiply => named(0x37, false),
            NumDivide => named(0x35, true),
            NumDecimal => named(0x53, false),
        },
        Key::Char(c) => {
            // The key that types this character on the user's layout (whatever shift state it needs: we name
            // the key, we don't type the character).
            let mut units = [0u16; 2];
            let unit = match c.encode_utf16(&mut units) {
                [u] => *u,
                _ => return Err(format!("{key}: not a key on this keyboard")),
            };
            let vk = unsafe { VkKeyScanExW(unit, layout) };
            if vk == -1 {
                return Err(format!(
                    "\"{key}\": no key for it on this keyboard layout (a named key like F1 works everywhere)"
                ));
            }
            let vk = u32::from((vk & 0xFF) as u8);
            let sc = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, Some(layout)) };
            if sc == 0 {
                return Err(format!(
                    "\"{key}\": no scan code for it on this keyboard layout"
                ));
            }
            ScanCode {
                code: (sc & 0xFF) as u16,
                extended: sc & 0xFF00 == 0xE000,
                modifier,
            }
        }
    })
}

/// Sends keys and mouse buttons as the core's outputs ask, changes only.
#[derive(Debug)]
pub struct KeyboardOutput {
    resolved: Resolved,
    keys_down: BTreeSet<ScanCode>,
    mouse_down: BTreeSet<MouseButton>,
}

impl KeyboardOutput {
    pub fn new(resolved: Resolved) -> Self {
        Self {
            resolved,
            keys_down: BTreeSet::new(),
            mouse_down: BTreeSet::new(),
        }
    }

    /// Finds the keys a live edit brought (found at the start for the profiles then: a key added later would be
    /// dropped silently). A key this layout doesn't have is an error, nothing learnt.
    pub fn learn<'a>(
        &mut self,
        combos: impl IntoIterator<Item = &'a KeyCombo>,
    ) -> Result<(), String> {
        let new: Vec<&KeyCombo> = combos
            .into_iter()
            .filter(|c| c.keys().iter().any(|k| !self.resolved.keys.contains_key(k)))
            .collect();
        let more = resolve(new)?;
        self.resolved.keys.extend(more.keys);
        Ok(())
    }

    /// Brings keys and mouse buttons to what `outputs` asks; with `allowed` false (the game isn't in front),
    /// releases everything instead and sends nothing new.
    pub fn write(&mut self, outputs: &Outputs, allowed: bool) {
        let wanted_keys: BTreeSet<ScanCode> = if allowed {
            outputs
                .keys
                .iter()
                .filter(|&(_, &held)| held)
                .flat_map(|(combo, _)| combo.keys())
                .filter_map(|k| self.resolved.keys.get(k).copied())
                .collect()
        } else {
            BTreeSet::new()
        };
        let wanted_mouse: BTreeSet<MouseButton> = if allowed {
            outputs
                .mouse
                .iter()
                .filter(|&(_, &held)| held)
                .map(|(&b, _)| b)
                .collect()
        } else {
            BTreeSet::new()
        };
        let mut inputs = Vec::new();
        // Up: other keys first, modifiers last. Down: modifiers first.
        let mut up: Vec<ScanCode> = self.keys_down.difference(&wanted_keys).copied().collect();
        up.sort_by_key(|k| k.modifier);
        let mut down: Vec<ScanCode> = wanted_keys.difference(&self.keys_down).copied().collect();
        down.sort_by_key(|k| !k.modifier);
        inputs.extend(up.iter().map(|&k| key_input(k, false)));
        inputs.extend(down.iter().map(|&k| key_input(k, true)));
        for &b in self.mouse_down.difference(&wanted_mouse) {
            inputs.push(mouse_input(b, false));
        }
        for &b in wanted_mouse.difference(&self.mouse_down) {
            inputs.push(mouse_input(b, true));
        }
        if allowed && outputs.wheel != 0 {
            inputs.push(INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        mouseData: (outputs.wheel * 120) as u32,
                        dwFlags: MOUSEEVENTF_WHEEL,
                        ..MOUSEINPUT::default()
                    },
                },
            });
        }
        if !inputs.is_empty() {
            send(&inputs);
        }
        self.keys_down = wanted_keys;
        self.mouse_down = wanted_mouse;
    }

    /// Releases every key and mouse button held.
    pub fn release_all(&mut self) {
        self.write(&Outputs::default(), false);
    }
}

impl Drop for KeyboardOutput {
    fn drop(&mut self) {
        self.release_all();
    }
}

fn key_input(key: ScanCode, down: bool) -> INPUT {
    let up = if down {
        KEYBD_EVENT_FLAGS(0)
    } else {
        KEYEVENTF_KEYUP
    };
    let ki = if key.code == 0 {
        KEYBDINPUT {
            wVk: VK_PAUSE,
            dwFlags: up,
            ..KEYBDINPUT::default()
        }
    } else {
        let extended = if key.extended {
            KEYEVENTF_EXTENDEDKEY
        } else {
            KEYBD_EVENT_FLAGS(0)
        };
        KEYBDINPUT {
            wVk: VIRTUAL_KEY(0),
            wScan: key.code,
            dwFlags: KEYEVENTF_SCANCODE | extended | up,
            ..KEYBDINPUT::default()
        }
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki },
    }
}

fn mouse_input(button: MouseButton, down: bool) -> INPUT {
    let (flags, data): (MOUSE_EVENT_FLAGS, u32) = match (button, down) {
        (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
        (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
        (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
        (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
        // XBUTTON1 / XBUTTON2.
        (MouseButton::Back, true) => (MOUSEEVENTF_XDOWN, 1),
        (MouseButton::Back, false) => (MOUSEEVENTF_XUP, 1),
        (MouseButton::Forward, true) => (MOUSEEVENTF_XDOWN, 2),
        (MouseButton::Forward, false) => (MOUSEEVENTF_XUP, 2),
        (MouseButton::WheelUp | MouseButton::WheelDown, _) => (MOUSE_EVENT_FLAGS(0), 0),
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                mouseData: data,
                dwFlags: flags,
                ..MOUSEINPUT::default()
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    // Fewer sent than asked: blocked by Windows (a window of a higher integrity level in front, EDGE_CASES
    // K1). Nothing to do about it here; `run` warns when the game runs as admin.
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}
