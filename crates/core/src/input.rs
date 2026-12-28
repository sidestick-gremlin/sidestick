//! Inputs: what physical devices report, normalized so the rest of the core never sees raw device ranges.

use std::fmt;

use uuid::Uuid;

/// Our internal device ID (DESIGN.md "Device identity"). Mappings only ever refer to this, never to hardware
/// IDs; the per-machine bindings file links it to a physical device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceId(pub Uuid);

impl DeviceId {
    /// Not a device: the zones of a profile, read as buttons (zone `i` is button `i + 1`, see
    /// [`crate::profile::zone_input`]).
    pub const ZONES: DeviceId = DeviceId(Uuid::nil());

    /// Not a device either: merge `i` of a profile, read as the X axis of `MERGES - i` (see
    /// [`crate::profile::merge_input`]). Real IDs are random (version 4), so they never land up there.
    pub const MERGES: u128 = u128::MAX;

    /// Nor this: stepped axis `i` of a profile, read as the X axis of `STEPPED - i` (see [`crate::stepped::stepped_input`]).
    pub const STEPPED: u128 = Self::MERGES - (1 << 16);

    /// A zone, a merge or a stepped axis: made by the profile, not read from a device.
    pub fn is_virtual(self) -> bool {
        self == Self::ZONES
            || crate::profile::merge_index(self).is_some()
            || crate::stepped::stepped_index(self).is_some()
    }

    /// A game device (IDEAS.md "Game readers: the shape"): the game telemetry of one add-on, its ID made from the
    /// add-on's signature, the same on every machine. A third family: neither a profile's zones and merges (it comes
    /// and goes, tracked like a device) nor a physical device (no bindings, pre-map, HidHide or health file).
    pub fn game(signature: &str) -> DeviceId {
        let hashed = Uuid::new_v5(&GAME_NAMESPACE, signature.as_bytes());
        let mut bytes = *hashed.as_bytes();
        bytes[..4].copy_from_slice(&GAME_MARK);
        DeviceId(uuid::Builder::from_custom_bytes(bytes).into_uuid())
    }

    /// Whether this is a game device: told from the ID alone (version 8, our mark). Real devices are random
    /// (version 4), [`Self::ZONES`] is nil and the merges sit at the top of the range (version 15): none is one.
    pub fn is_game(self) -> bool {
        self.0.get_version_num() == 8 && self.0.as_bytes()[..4] == GAME_MARK
    }

    /// A device the user plugs in: neither the profile's zones and merges nor a game device.
    pub fn is_physical(self) -> bool {
        !self.is_virtual() && !self.is_game()
    }
}

/// The namespace a game device's ID is made in (an arbitrary one of ours, fixed forever: changing it changes every
/// game device's ID).
const GAME_NAMESPACE: Uuid = Uuid::from_u128(0x5d1e_57c4_9a3b_4e6f_8c2d_7b1a_0f9e_4c3d);

/// The first four bytes of every game device's ID: "SStg", SideStick telemetry game.
const GAME_MARK: [u8; 4] = *b"SStg";

impl fmt::Display for DeviceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// The eight axes that both DirectInput and vJoy know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Axis {
    X,
    Y,
    Z,
    Rx,
    Ry,
    Rz,
    Slider0,
    Slider1,
}

impl Axis {
    pub const ALL: [Axis; 8] = [
        Axis::X,
        Axis::Y,
        Axis::Z,
        Axis::Rx,
        Axis::Ry,
        Axis::Rz,
        Axis::Slider0,
        Axis::Slider1,
    ];
}

/// One control on a device. Buttons and hats are numbered from 1, like in vJoy and device software.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Control {
    Axis(Axis),
    Button(u16),
    Hat(u8),
    /// A game device's value with known bounds (hull %), numbered from 1 (the profile's
    /// [`crate::profile::GameInputs`] names it). Read as an axis ([`InputValue::Axis`], scaled by the add-on from its
    /// range): zones and conditions read it like one. Never sent to vJoy, so not one of vJoy's eight axes: a game
    /// has as many as it gives.
    Value(u16),
    /// A game device's number with a unit and no bounds (airspeed in knots), numbered from 1 among the game's numbers.
    /// Read as [`InputValue::Number`], in its unit: only its zones read it (typed in that unit, with a let-go margin of
    /// their own: IDEAS.md "The MSFS add-on, its first step", point 6). Never an axis, never sent anywhere.
    Number(u16),
    /// A knob's clicks counted by its device's own thread, by the button they're played on (a Loupedeck's knobs: the presses go
    /// out one at a time, behind a fast hand). Read as [`InputValue::Clicks`], by the stepped axes alone
    /// ([`crate::stepped`]): never in a profile, nothing to map.
    Clicks(u16),
}

impl Control {
    /// An axis, a game value or a game number: read through zones (conditions through a zone), never as a button.
    pub fn reads_as_axis(self) -> bool {
        matches!(
            self,
            Control::Axis(_) | Control::Value(_) | Control::Number(_)
        )
    }
}

/// One control on one device: the source of an action stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct InputRef {
    pub device: DeviceId,
    pub control: Control,
}

/// Hat (POV) position, the way DirectInput and vJoy's continuous POV report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HatValue {
    #[default]
    Centered,
    /// Hundredths of a degree, clockwise from up: 0 = up, 9000 = right, 18000 = down, 27000 = left.
    Direction(u16),
}

/// The current value of one input.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputValue {
    /// Normalized to -1.0 ..= 1.0 by the input backend, whatever the device's raw range.
    Axis(f64),
    Button(bool),
    Hat(HatValue),
    /// A game number in its unit (airspeed in knots), any finite value: [`Control::Number`]'s, never an axis's.
    Number(f64),
    /// [`Control::Clicks`]'s: every click so far, a running count that only grows, and the one its button last played.
    Clicks {
        total: u32,
        played: u32,
    },
}
