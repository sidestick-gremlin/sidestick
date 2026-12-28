//! Outputs: where mapped values go.
//!
//! vJoy only for milestone 1. Keyboard, mouse, mode switches and LEDs (DESIGN.md "LED control") join later,
//! as new variants of [`Output`] and new action kinds, without changing the existing ones.

use crate::input::Axis;

/// A vJoy device number. vJoy numbers its devices 1 to 16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VJoyId(pub u8);

impl VJoyId {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 16;

    pub fn is_valid(self) -> bool {
        (Self::MIN..=Self::MAX).contains(&self.0)
    }
}

/// vJoy's per-device limits: 8 axes, 128 buttons, 4 hats.
pub const VJOY_MAX_BUTTONS: u16 = 128;
pub const VJOY_MAX_HATS: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VJoyAxis {
    pub device: VJoyId,
    pub axis: Axis,
}

/// Buttons are numbered from 1, like in vJoy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VJoyButton {
    pub device: VJoyId,
    pub button: u16,
}

/// Hats are numbered from 1, like in vJoy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VJoyHat {
    pub device: VJoyId,
    pub hat: u8,
}

/// Any output target.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Output {
    VJoyAxis(VJoyAxis),
    VJoyButton(VJoyButton),
    VJoyHat(VJoyHat),
}
