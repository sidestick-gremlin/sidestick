//! Output backends: vJoy first (via `vJoyInterface.dll`), behind a backend trait so ViGEm can be added later;
//! device LEDs ([`led`], a module per [`brand`], Virpil first).
//!
//! A backend takes the [`Outputs`] the core computed and sends them to the virtual devices. Only values
//! that changed since the last write are sent. When the backend is dropped, everything it drove goes back to
//! neutral (DESIGN.md "Reliability": fail safe).

use std::fmt;
use std::time::Duration;

use sidestick_core::eval::Outputs;
use sidestick_core::input::{Axis, HatValue};
use sidestick_core::output::VJoyId;

pub mod brand;
#[cfg(windows)]
mod hid;
#[cfg(windows)]
pub mod keyboard;
pub mod led;
pub mod share;
pub mod sony;
pub mod virpil;
#[cfg(windows)]
pub mod vjoy;
#[cfg(windows)]
mod vjoy_window;

/// Who holds a vJoy device. vJoy allows one feeder per device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VJoyStatus {
    /// Nobody: we can take it.
    Free,
    /// We hold it.
    Ours,
    /// Another program holds it (Joystick Gremlin, for example), with its process ID when vJoy knows it.
    Busy {
        owner: Option<u32>,
    },
    /// Not configured in vJoy.
    Missing,
    Unknown,
}

/// How a vJoy device's hats report, as set in vJoy's configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HatKind {
    /// Any angle (hundredths of a degree).
    Continuous,
    /// Four directions only.
    Discrete,
}

/// One configured vJoy device.
#[derive(Debug, Clone, PartialEq)]
pub struct VJoyDevice {
    pub id: VJoyId,
    pub status: VJoyStatus,
    /// The axes it has, in [`Axis::ALL`] order.
    pub axes: Vec<Axis>,
    pub buttons: u16,
    pub hats: u8,
    pub hat_kind: HatKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OutputError {
    /// `vJoyInterface.dll` couldn't be loaded: vJoy isn't installed, or not where we looked.
    NotInstalled(String),
    /// vJoy is installed but its driver is disabled.
    Disabled,
    /// The vJoy device isn't configured.
    Missing(VJoyId),
    /// Another program holds the vJoy device.
    Busy { id: VJoyId, owner: Option<u32> },
    /// The device was free, but vJoy refused to give it to us.
    AcquireFailed(VJoyId),
    /// The profile writes to a device we didn't open.
    NotOpen(VJoyId),
    /// A vJoy device stayed lost past [`VJOY_GIVE_UP`]: its writes failed and it couldn't be taken again.
    Lost(VJoyId),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutputError::NotInstalled(e) => write!(f, "vJoy isn't installed ({e})"),
            OutputError::Disabled => write!(f, "vJoy is installed but disabled"),
            OutputError::Missing(id) => write!(f, "vJoy device {} isn't configured", id.0),
            OutputError::Busy {
                id,
                owner: Some(pid),
            } => write!(
                f,
                "vJoy device {} is in use by another program (process {pid})",
                id.0
            ),
            OutputError::Busy { id, owner: None } => {
                write!(f, "vJoy device {} is in use by another program", id.0)
            }
            OutputError::AcquireFailed(id) => write!(f, "vJoy refused to give us device {}", id.0),
            OutputError::NotOpen(id) => write!(f, "vJoy device {} wasn't opened", id.0),
            OutputError::Lost(id) => write!(
                f,
                "vJoy device {} stopped taking our values and couldn't be taken again (vJoy restarted?)",
                id.0
            ),
        }
    }
}

impl std::error::Error for OutputError {}

/// Something that takes the core's outputs.
pub trait OutputBackend {
    /// Sends every value that changed since the last write.
    fn write(&mut self, outputs: &Outputs) -> Result<(), OutputError>;

    /// Puts everything this backend drove back to neutral.
    fn neutral(&mut self);
}

/// The generic desktop axis usages (X 0x30 … Slider 0x36, Dial 0x37) a HID report descriptor declares: what Windows
/// gives the device. vJoyInterface's `GetVJDAxisExist` said all 8 for a vJoy device set to 4 in vJoyConf (joy.cpl and
/// the registry said 4), so the axes come from vJoy's descriptor in the registry.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn descriptor_axis_usages(descriptor: &[u8]) -> std::collections::BTreeSet<u32> {
    const GENERIC_DESKTOP: u32 = 0x01;
    let axis = |u: u32| (0x30..=0x37).contains(&u);
    let mut out = std::collections::BTreeSet::new();
    let (mut page, mut min) = (0u32, None::<u32>);
    let mut i = 0;
    while i < descriptor.len() {
        let prefix = descriptor[i];
        if prefix == 0xFE {
            // A long item: its size in the next byte, skipped.
            let size = descriptor.get(i + 1).copied().unwrap_or(0) as usize;
            i += 3 + size;
            continue;
        }
        let size = [0, 1, 2, 4][usize::from(prefix & 0x03)];
        let Some(data) = descriptor.get(i + 1..i + 1 + size) else {
            break;
        };
        let value = (data.iter().rev()).fold(0u32, |v, &b| (v << 8) | u32::from(b));
        // A 4-byte usage carries its page in the high half.
        let (usage_page, usage) = match size {
            4 => (value >> 16, value & 0xFFFF),
            _ => (page, value),
        };
        match prefix & 0xFC {
            0x04 => page = value, // Usage Page (global)
            0x08 if usage_page == GENERIC_DESKTOP && axis(usage) => {
                // Usage (local)
                out.insert(usage);
            }
            0x18 if usage_page == GENERIC_DESKTOP => min = Some(usage), // Usage Minimum
            0x28 if usage_page == GENERIC_DESKTOP => {
                // Usage Maximum: the range's axes.
                if let Some(lo) = min.take() {
                    out.extend((lo..=usage).filter(|&u| axis(u)));
                }
            }
            0x80 | 0x90 | 0xB0 | 0xA0 | 0xC0 => min = None, // a main item ends the local ones
            _ => {}
        }
        i += 1 + size;
    }
    out
}

/// -1.0 ..= 1.0 → the device's raw range.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn axis_to_raw(v: f64, min: i32, max: i32) -> i32 {
    let t = (v.clamp(-1.0, 1.0) + 1.0) / 2.0;
    (f64::from(min) + t * (f64::from(max) - f64::from(min))).round() as i32
}

/// The device's raw range → -1.0 ..= 1.0 (what vJoy holds, for the live output window).
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn raw_to_axis(raw: i32, min: i32, max: i32) -> f64 {
    if max <= min {
        return 0.0;
    }
    let t = (f64::from(raw) - f64::from(min)) / (f64::from(max) - f64::from(min));
    (t * 2.0 - 1.0).clamp(-1.0, 1.0)
}

/// What a vJoy device holds now, as last written (the live output window).
#[derive(Debug, Clone, PartialEq)]
pub struct Holds {
    /// Every axis the device has: the axis, where it is, where Off leaves it (both -1.0 ..= 1.0).
    pub axes: Vec<(Axis, f64, f64)>,
    /// The buttons pressed, in number order.
    pub buttons: Vec<u16>,
    /// The hats not centered, in number order.
    pub hats: Vec<(u8, HatValue)>,
}

/// A hat for a four-direction vJoy hat: 0 up, 1 right, 2 down, 3 left, -1 centered. Diagonals go to the
/// nearest direction.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn hat_to_discrete(hat: HatValue) -> i32 {
    match hat {
        HatValue::Centered => -1,
        HatValue::Direction(d) => ((u32::from(d) + 4500) / 9000 % 4) as i32,
    }
}

/// A hat for a continuous vJoy hat: hundredths of a degree, or `u32::MAX` (-1) centered.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn hat_to_continuous(hat: HatValue) -> u32 {
    match hat {
        HatValue::Centered => u32::MAX,
        HatValue::Direction(d) => u32::from(d) % 36000,
    }
}

/// vJoy's ID for an axis (its HID usage).
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn axis_usage(axis: Axis) -> u32 {
    match axis {
        Axis::X => 0x30,
        Axis::Y => 0x31,
        Axis::Z => 0x32,
        Axis::Rx => 0x33,
        Axis::Ry => 0x34,
        Axis::Rz => 0x35,
        Axis::Slider0 => 0x36,
        Axis::Slider1 => 0x37,
    }
}

/// What happened to a vJoy device we hold, outside a write's result (the session log).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VJoyEvent {
    /// A write failed (vJoy's driver restarted, for one): its values only fill our cache until it's taken again.
    /// The status vJoy gave right then.
    Lost { id: VJoyId, status: VJoyStatus },
    /// Taken again and sent everything we hold, this long after it was lost.
    Retaken { id: VJoyId, after: Duration },
    /// The DLL's window wasn't found: a serial port or a drive unplugged makes it let go of every device (EDGE_CASES V7).
    Unguarded,
}

impl fmt::Display for VJoyEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VJoyEvent::Lost { id, status } => write!(
                f,
                "vJoy device {} stopped taking our values (vJoy says {status:?}): trying to take it again",
                id.0
            ),
            VJoyEvent::Retaken { id, after } => write!(
                f,
                "vJoy device {} taken again after {} ms, every value sent again",
                id.0,
                after.as_millis()
            ),
            VJoyEvent::Unguarded => f.write_str(
                "vJoy: its DLL's window wasn't found, so a USB key or a serial device unplugged may cut vJoy for half a second",
            ),
        }
    }
}

/// How often a lost vJoy device is tried again.
pub const VJOY_RETRY: Duration = Duration::from_millis(500);
/// How long a vJoy device may stay lost before the run stops with a red flag: a driver restart (vJoyConf, a
/// device disabled and enabled) takes a few seconds.
pub const VJOY_GIVE_UP: Duration = Duration::from_secs(15);

/// What to do with a lost vJoy device now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Retake {
    Wait,
    Try,
    GiveUp,
}

/// Lost for `lost`, last tried `tried` ago; `now` (the last neutral, as the run ends) always tries.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows backend; tested everywhere
pub(crate) fn retake_due(lost: Duration, tried: Duration, now: bool) -> Retake {
    if now {
        Retake::Try
    } else if lost >= VJOY_GIVE_UP {
        Retake::GiveUp
    } else if tried >= VJOY_RETRY {
        Retake::Try
    } else {
        Retake::Wait
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vjoy_descriptor_gives_only_the_axes_it_declares() {
        // A real vJoy 1 set to X, Y, Z, Rx in vJoyConf: 4 axes, the other 12 inputs constants, 4
        // hats, 88 buttons. vJoyInterface said 8 axes.
        #[rustfmt::skip]
        let device01 = [
            0x05, 0x01, 0x15, 0x00, 0x09, 0x04, 0xA1, 0x01, 0x05, 0x01, 0x85, 0x01, 0x09, 0x01, 0x15, 0x00, 0x26, 0xFF,
            0x7F, 0x75, 0x20, 0x95, 0x01, 0xA1, 0x00, 0x09, 0x30, 0x81, 0x02, 0x09, 0x31, 0x81, 0x02, 0x09, 0x32, 0x81,
            0x02, 0x09, 0x33, 0x81, 0x02, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81,
            0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0x81, 0x01, 0xC0, 0x15, 0x00, 0x27, 0x3C, 0x8C, 0x00,
            0x00, 0x35, 0x00, 0x47, 0x3C, 0x8C, 0x00, 0x00, 0x65, 0x14, 0x75, 0x20, 0x95, 0x01, 0x09, 0x39, 0x81, 0x02,
            0x09, 0x39, 0x81, 0x02, 0x09, 0x39, 0x81, 0x02, 0x09, 0x39, 0x81, 0x02, 0x05, 0x09, 0x15, 0x00, 0x25, 0x01,
            0x55, 0x00, 0x65, 0x00, 0x19, 0x01, 0x29, 0x58, 0x75, 0x01, 0x95, 0x58, 0x81, 0x02, 0x75, 0x28, 0x95, 0x01,
            0x81, 0x01, 0xC0,
        ];
        assert_eq!(
            descriptor_axis_usages(&device01),
            [0x30, 0x31, 0x32, 0x33].into()
        );
        // A range of axes, and a button range (another page) that isn't one.
        let ranged = [
            0x05, 0x01, 0x19, 0x30, 0x29, 0x32, 0x81, 0x02, 0x05, 0x09, 0x19, 0x30, 0x29, 0x37,
            0x81, 0x02,
        ];
        assert_eq!(descriptor_axis_usages(&ranged), [0x30, 0x31, 0x32].into());
        // Cut short: what was read so far, no panic.
        assert_eq!(descriptor_axis_usages(&device01[..28]), [0x30].into());
        assert!(descriptor_axis_usages(&[]).is_empty());
    }

    /// A real vJoy 1 at full size (2026-11-21, read from the
    /// registry): 8 axes, Slider 0x36 and Dial 0x37 (Slider1), not 0x36 twice; 4 hats, 126 buttons.
    #[test]
    fn a_full_size_vjoy_descriptor_gives_all_eight_axes() {
        let hex = concat!(
            "050115000904A101050185010901150026FF7F75209501A10009308102093181020932810209338102093481020935810209",
            "36810209378102810181018101810181018101810181018101C01500273C8C00003500473C8C0000651475209501093981",
            "02093981020939810209398102050915002501550065001901297E7501957E8102750295018101C0",
        );
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        // Read whole, as `registry_axes` does: 2 bytes past its `HidReportDescriptorSize` (0x89), harmless.
        assert_eq!(bytes.len(), 0x8B);
        assert_eq!(descriptor_axis_usages(&bytes), (0x30..=0x37).collect());
    }

    #[test]
    fn a_lost_vjoy_device_is_tried_again_then_given_up() {
        let ms = Duration::from_millis;
        assert_eq!(retake_due(ms(100), ms(100), false), Retake::Wait);
        assert_eq!(retake_due(ms(600), VJOY_RETRY, false), Retake::Try);
        assert_eq!(retake_due(VJOY_GIVE_UP, ms(0), false), Retake::GiveUp);
        // The last neutral, as the run ends, always tries.
        assert_eq!(retake_due(VJOY_GIVE_UP, ms(0), true), Retake::Try);
        assert_eq!(retake_due(ms(0), ms(0), true), Retake::Try);
    }

    #[test]
    fn axes_span_the_device_range() {
        assert_eq!(axis_to_raw(-1.0, 0, 32767), 0);
        assert_eq!(axis_to_raw(1.0, 0, 32767), 32767);
        assert_eq!(axis_to_raw(0.0, 0, 32767), 16384);
        assert_eq!(axis_to_raw(2.0, 0, 32767), 32767);
        assert_eq!(axis_to_raw(0.0, 1, 32768), 16385);
        // Back again: the ends and the middle (the live output window reads what we wrote).
        assert_eq!(raw_to_axis(0, 0, 32767), -1.0);
        assert_eq!(raw_to_axis(32767, 0, 32767), 1.0);
        assert!((raw_to_axis(axis_to_raw(0.3, 1, 32768), 1, 32768) - 0.3).abs() < 1e-4);
        assert_eq!(raw_to_axis(5, 5, 5), 0.0);
    }

    #[test]
    fn discrete_hats_take_the_nearest_direction() {
        assert_eq!(hat_to_discrete(HatValue::Centered), -1);
        assert_eq!(hat_to_discrete(HatValue::Direction(0)), 0);
        assert_eq!(hat_to_discrete(HatValue::Direction(9000)), 1);
        assert_eq!(hat_to_discrete(HatValue::Direction(18000)), 2);
        assert_eq!(hat_to_discrete(HatValue::Direction(27000)), 3);
        assert_eq!(hat_to_discrete(HatValue::Direction(4400)), 0);
        assert_eq!(hat_to_discrete(HatValue::Direction(35000)), 0);
    }

    #[test]
    fn continuous_hats() {
        assert_eq!(hat_to_continuous(HatValue::Centered), u32::MAX);
        assert_eq!(hat_to_continuous(HatValue::Direction(13500)), 13500);
    }
}
