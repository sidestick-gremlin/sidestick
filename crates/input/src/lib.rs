//! Input device backends: DirectInput first, behind a backend trait so XInput can be added later.
//!
//! A backend lists the connected devices ([`DeviceInfo`], which carries everything the fingerprint needs,
//! DESIGN.md "Device identity") and opens them for reading. Values come out already normalized, the way
//! `sidestick-core` wants them: axes -1.0 ..= 1.0, buttons and hats numbered from 1.

use std::fmt;

use sidestick_core::bindings::Fingerprint;
use sidestick_core::input::{Axis, Control, HatValue, InputValue};

#[cfg(windows)]
pub mod changes;
#[cfg(windows)]
pub mod devices;
#[cfg(windows)]
pub mod directinput;
#[cfg(windows)]
pub mod hid_record;
#[cfg(windows)]
pub mod hidhide;
pub mod loupedeck;
pub mod record;

/// vJoy's own USB IDs. Its devices are outputs: never read them as inputs (EDGE_CASES D6), except to
/// look at what we send (`monitor --vjoy`).
pub const VJOY_VID: u16 = 0x1234;
pub const VJOY_PID: u16 = 0xBEAD;

/// A connected device, as the backend sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceInfo {
    /// The backend's ID for this device while it stays plugged in (DirectInput: the instance GUID).
    /// Not stable across machines or replugs: the fingerprint is what identifies a device.
    pub instance: String,
    /// The name Windows shows (usually the product name).
    pub name: String,
    pub product: String,
    pub vid: u16,
    pub pid: u16,
    /// The HID device path, which includes the USB port and interface.
    pub path: Option<String>,
    pub serial: Option<String>,
    /// The USB interface number, for composite devices (EDGE_CASES D7).
    pub interface: Option<u8>,
    /// The axes the device has, in [`Axis::ALL`] order.
    pub axes: Vec<Axis>,
    pub buttons: u16,
    pub hats: u8,
}

impl DeviceInfo {
    pub fn is_vjoy(&self) -> bool {
        self.vid == VJOY_VID && self.pid == VJOY_PID
    }

    /// What recognizes this device later (DESIGN.md "Device identity").
    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint {
            vid: self.vid,
            pid: self.pid,
            name: self.product.clone(),
            serial: self.serial.clone(),
            interface: self.interface,
            path: self.path.clone(),
            axes: self.axes.clone(),
            buttons: self.buttons,
            hats: self.hats,
        }
    }
}

/// Every value of one device, read at the same moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub axes: Vec<(Axis, f64)>,
    /// Button 1 first.
    pub buttons: Vec<bool>,
    /// Hat 1 first.
    pub hats: Vec<HatValue>,
    /// The buttons whose clicks the device's own thread counts (a Loupedeck's knobs); none on any other device.
    pub clicks: Vec<Clicks>,
    /// The last finger to land on a strip that has screens of its own; None on any other device.
    pub landed: Option<Landed>,
}

/// Where a finger landed on a strip, for "Show on": its axis says how far it is, not that it was touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landed {
    /// The fingers so far: a new one, a new number.
    pub count: u32,
    pub on: sidestick_core::screen::ScreenId,
}

/// A button's clicks, counted: a knob's, faster than the presses played for them ([`Control::Clicks`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clicks {
    pub button: u16,
    /// Every click so far. It only grows, unplugged and back too.
    pub total: u32,
    /// The click its button last played.
    pub played: u32,
}

impl Snapshot {
    /// The snapshot as `sidestick-core` inputs.
    pub fn values(&self) -> impl Iterator<Item = (Control, InputValue)> + '_ {
        let axes = self
            .axes
            .iter()
            .map(|&(axis, v)| (Control::Axis(axis), InputValue::Axis(v)));
        let buttons = (1..)
            .zip(&self.buttons)
            .map(|(n, &b)| (Control::Button(n), InputValue::Button(b)));
        let hats = (1..)
            .zip(&self.hats)
            .map(|(n, &h)| (Control::Hat(n), InputValue::Hat(h)));
        axes.chain(buttons).chain(hats)
    }

    /// The clicks counted, as inputs: for the engine's stepped axes alone, nothing to press or to find.
    pub fn counts(&self) -> impl Iterator<Item = (Control, InputValue)> + '_ {
        self.clicks.iter().map(|c| {
            let value = InputValue::Clicks {
                total: c.total,
                played: c.played,
            };
            (Control::Clicks(c.button), value)
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputError {
    /// The device was unplugged (or hidden) while we were reading it.
    Disconnected,
    /// A call into the backend failed.
    Backend(String),
}

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InputError::Disconnected => write!(f, "device disconnected"),
            InputError::Backend(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for InputError {}

/// A source of input devices.
pub trait InputBackend {
    type Device: InputDevice;

    /// The devices connected now.
    fn devices(&mut self) -> Result<Vec<DeviceInfo>, InputError>;

    fn open(&mut self, device: &DeviceInfo) -> Result<Self::Device, InputError>;
}

/// An open device.
pub trait InputDevice {
    fn info(&self) -> &DeviceInfo;

    /// Reads every value now. Right after opening, the values can all be zero until the device's first
    /// report arrives (EDGE_CASES D10).
    fn poll(&mut self) -> Result<Snapshot, InputError>;
}

/// Raw axis value in the range the backend asks the driver for (`-AXIS_MAX ..= AXIS_MAX`) → -1.0 ..= 1.0.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) const AXIS_MAX: i32 = 32767;

#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn normalize_axis(raw: i32) -> f64 {
    (f64::from(raw) / f64::from(AXIS_MAX)).clamp(-1.0, 1.0)
}

/// A POV value as DirectInput reports it: hundredths of a degree, or 0xFFFF in the low word when centered.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn hat_value(raw: u32) -> HatValue {
    if raw & 0xFFFF == 0xFFFF || raw >= 36000 {
        HatValue::Centered
    } else {
        HatValue::Direction(raw as u16)
    }
}

/// The USB interface number in a HID device path (`…&mi_01…`), if the device is composite.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn interface_from_path(path: &str) -> Option<u8> {
    let lower = path.to_ascii_lowercase();
    let at = lower.find("&mi_")? + 4;
    u8::from_str_radix(lower.get(at..at + 2)?, 16).ok()
}

/// A game controller as Windows' device list shows it: USB IDs and interface, nothing more (we may not be
/// allowed to open it: HidHide).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct UsbIds {
    pub vid: u16,
    pub pid: u16,
    pub interface: Option<u8>,
}

impl UsbIds {
    pub fn is_vjoy(&self) -> bool {
        self.vid == VJOY_VID && self.pid == VJOY_PID
    }
}

/// The USB IDs in a HID hardware ID or instance path: USB's `HID\VID_3344&PID_40D7&REV_0100&MI_00`, or Bluetooth's
/// `HID\{00001124-…}_VID&0002054C_PID&0CE6&Col01` (classic: the ID's source then the vendor, 8 digits) and
/// `HID\{00001812-…}_Dev_VID&02045E_PID&0B13_REV&0509` (Low Energy: 6 digits): the vendor is the last 4 (EDGE_CASES
/// D27, a hidden DualSense read "not hidden").
pub fn parse_hardware_id(id: &str) -> Option<UsbIds> {
    let upper = id.to_ascii_uppercase();
    // The hex digits right after `key`, as many as there are.
    let digits = |key: &str| -> Option<&str> {
        let at = upper.find(key)? + key.len();
        let rest = upper.get(at..)?;
        let end = rest
            .find(|c: char| !c.is_ascii_hexdigit())
            .unwrap_or(rest.len());
        Some(&rest[..end])
    };
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let (vid, pid) = match (digits("VID_"), digits("PID_")) {
        (Some(v), Some(p)) => (hex(v.get(..4)?)?, hex(p.get(..4)?)?),
        _ => {
            let v = digits("VID&")?;
            let p = digits("PID&")?;
            (hex(v.get(v.len().checked_sub(4)?..)?)?, hex(p.get(..4)?)?)
        }
    };
    Some(UsbIds {
        vid: vid as u16,
        pid: pid as u16,
        interface: digits("MI_")
            .and_then(|i| hex(i.get(..2)?))
            .map(|i| i as u8),
    })
}

/// The game controllers Windows has but the backend doesn't show us: hidden from this app (HidHide,
/// EDGE_CASES D5). vJoy devices don't count. Identical devices are counted one by one.
pub fn hidden(present: &[UsbIds], seen: &[DeviceInfo]) -> Vec<UsbIds> {
    let mut seen: Vec<UsbIds> = seen
        .iter()
        .map(|d| UsbIds {
            vid: d.vid,
            pid: d.pid,
            interface: d.interface,
        })
        .collect();
    let mut out = Vec::new();
    for p in present.iter().filter(|p| !p.is_vjoy()) {
        match seen.iter().position(|s| s == p) {
            Some(i) => {
                seen.swap_remove(i);
            }
            None => out.push(*p),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_cover_the_full_range() {
        assert_eq!(normalize_axis(0), 0.0);
        assert_eq!(normalize_axis(AXIS_MAX), 1.0);
        assert_eq!(normalize_axis(-AXIS_MAX), -1.0);
        assert_eq!(normalize_axis(-AXIS_MAX - 1), -1.0);
    }

    #[test]
    fn hats_centered_or_direction() {
        assert_eq!(hat_value(0xFFFF_FFFF), HatValue::Centered);
        assert_eq!(hat_value(0xFFFF), HatValue::Centered);
        assert_eq!(hat_value(0), HatValue::Direction(0));
        assert_eq!(hat_value(9000), HatValue::Direction(9000));
    }

    #[test]
    fn interface_number_from_path() {
        let p = r"\\?\hid#vid_3344&pid_412f&mi_01&col01#8&2a1b&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(interface_from_path(p), Some(1));
        assert_eq!(
            interface_from_path(r"\\?\HID#VID_1234&PID_BEAD#1&2&0&0000#{…}"),
            None
        );
    }

    #[test]
    fn hardware_ids() {
        assert_eq!(
            parse_hardware_id(r"HIDVID_3344&PID_40D7&REV_0100&MI_00"),
            Some(UsbIds {
                vid: 0x3344,
                pid: 0x40D7,
                interface: Some(0)
            })
        );
        assert_eq!(
            parse_hardware_id(r"HIDVID_1234&PID_BEAD&REV_0219&Col03"),
            Some(UsbIds {
                vid: 0x1234,
                pid: 0xBEAD,
                interface: None
            })
        );
        assert_eq!(parse_hardware_id("HID_DEVICE_UP:0001_U:0004"), None);
    }

    #[test]
    fn hidden_devices_are_the_ones_we_dont_see() {
        let ids = |vid, pid| UsbIds {
            vid,
            pid,
            interface: Some(0),
        };
        let seen = DeviceInfo {
            instance: String::new(),
            name: "stick".into(),
            product: "stick".into(),
            vid: 0x3344,
            pid: 0x40D7,
            path: None,
            serial: None,
            interface: Some(0),
            axes: vec![],
            buttons: 0,
            hats: 0,
        };
        let vjoy = UsbIds {
            vid: VJOY_VID,
            pid: VJOY_PID,
            interface: None,
        };
        // Two identical sticks, we see one; the vJoy device never counts.
        let present = [
            ids(0x3344, 0x40D7),
            ids(0x3344, 0x40D7),
            ids(0x3344, 0x0196),
            vjoy,
        ];
        assert_eq!(
            hidden(&present, &[seen]),
            [ids(0x3344, 0x40D7), ids(0x3344, 0x0196)]
        );
        assert!(hidden(&[vjoy], &[]).is_empty());
    }

    #[test]
    fn snapshot_numbers_buttons_and_hats_from_1() {
        let s = Snapshot {
            axes: vec![(Axis::X, 0.5)],
            buttons: vec![false, true],
            hats: vec![HatValue::Direction(18000)],
            clicks: vec![Clicks {
                button: 2,
                total: 5,
                played: 4,
            }],
            landed: None,
        };
        let v: Vec<_> = s.values().collect();
        assert_eq!(
            v,
            [
                (Control::Axis(Axis::X), InputValue::Axis(0.5)),
                (Control::Button(1), InputValue::Button(false)),
                (Control::Button(2), InputValue::Button(true)),
                (Control::Hat(1), InputValue::Hat(HatValue::Direction(18000))),
            ]
        );
        // Its counts apart: nothing to press, nothing to find.
        let counted = InputValue::Clicks {
            total: 5,
            played: 4,
        };
        assert_eq!(
            s.counts().collect::<Vec<_>>(),
            [(Control::Clicks(2), counted)]
        );
    }
}
