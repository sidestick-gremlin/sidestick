//! What a macro's step or a cycle's row presses, by its kind: the entries of their "Add" lists before the add-ons (one
//! list and one card for both). Pure: no egui; drawn by `target_ui` (Windows).

use sidestick_core::keys::{KeyCombo, MouseButton};
use sidestick_core::macros::Target;

/// A game command has none: its add-on names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Key,
    Mouse,
    /// vJoy is an output, never recorded: it's picked here.
    VJoy,
    /// A device's button, whose stack runs as if pressed.
    Device,
}

impl Kind {
    pub fn of(target: &Target) -> Option<Self> {
        Some(match target {
            Target::Key(_) => Self::Key,
            Target::Mouse(_) => Self::Mouse,
            Target::VJoy(_) => Self::VJoy,
            Target::Device(_) => Self::Device,
            Target::Game(..) => return None,
        })
    }

    /// Its word's key.
    pub fn word(self) -> &'static str {
        match self {
            Self::Key => "target.key",
            Self::Mouse => "target.mouse",
            Self::VJoy => "target.vjoy",
            Self::Device => "target.device",
        }
    }
}

/// A new one's key, to change at once: no game binds it.
pub fn new_key() -> Target {
    Target::Key(KeyCombo::parse("F13").expect("a key name"))
}

pub fn new_mouse() -> Target {
    Target::Mouse(MouseButton::Left)
}
