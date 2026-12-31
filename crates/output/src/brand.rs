//! The brands whose LEDs we drive (DESIGN.md "LED control", Brands): a module per brand, built in, picked by the
//! device's USB vendor ID. What makes a device "have LEDs" is here: the rest of the app asks [`has_leds`], lists
//! with [`interfaces`] and opens with [`open`], never a brand by name.

use sidestick_core::bindings::Fingerprint;
use sidestick_core::brand::{Brand, LOUPEDECK_LIVE_PID, LOUPEDECK_VID};
use sidestick_core::led::{LedId, LoupedeckLed, SonyLed, VirpilLed};
use sidestick_core::notice::Unreached;

use crate::{sony, virpil};

#[cfg(windows)]
use crate::led::{LedBackend, LedError};

/// Feature reports: (report ID, length with the ID).
pub type FeatureReports = Vec<(u8, u16)>;

/// A HID interface of a device of a known brand, as Windows lists it: LED one or not (its brand says,
/// [`LedInterface::takes_leds`]).
#[derive(Debug, Clone, PartialEq)]
pub struct LedInterface {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub product: String,
    /// The device's serial number: the same on all its interfaces, so it finds its binding.
    pub serial: Option<String>,
    pub usage_page: u16,
    /// The top usage of that page (a gamepad: 5 on page 1).
    pub usage: u16,
    /// The output report's length, report ID included (0: none).
    pub output_len: u16,
    /// The longest feature report's length, report ID included (0: none): what Windows wants to be given.
    pub feature_len: u16,
    /// Each feature report the interface has: its ID and its length, ID included.
    pub feature_reports: FeatureReports,
    /// The usage page of every output and feature field, each once (the unknown LED device's sort, G24).
    pub sent_pages: Vec<u16>,
    /// Its USB device in Windows' device tree (the first parent that's neither a HID collection nor a USB interface
    /// of a composite device): the same for all of one device's interfaces, and the port's when there's no serial
    /// (DESIGN.md "LED control", "Paired without asking first"). Compared whole, never parsed. `None`: not found.
    pub parent: Option<String>,
}

impl LedInterface {
    pub fn brand(&self) -> Option<LedBrand> {
        LedBrand::of(self.vid)
    }

    /// The one interface of its device we may send LED reports to, as its brand knows it.
    pub fn takes_leds(&self) -> bool {
        match self.brand() {
            Some(LedBrand::Virpil) => virpil::takes_leds(self),
            Some(LedBrand::Sony) => sony::takes_leds(self),
            // Never a HID interface: its serial port, as the app lists it.
            Some(LedBrand::Loupedeck) => self.pid == LOUPEDECK_LIVE_PID,
            None => false,
        }
    }
}

/// How a bound device's LED interface was found ([`pick`]): what `led list` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pairing {
    /// The only interface with its USB IDs.
    OnlyOne,
    /// The one with its serial.
    Serial,
    /// Twins without a serial: the one under the same USB device as the input it's read from.
    UsbParent,
}

/// Whether a LED interface may belong to this bound device: same USB IDs, and the same serial when both have one.
pub fn same_device(f: &Fingerprint, i: &LedInterface) -> bool {
    f.vid == i.vid
        && f.pid == i.pid
        && (f.serial.is_none() || i.serial.is_none() || f.serial == i.serial)
}

/// The LED interface of a bound device, among every interface of the known brands found (LED ones or not: the
/// input's own is how twins are told apart). The only one with its USB IDs; else the one with its serial; else
/// the one under the same USB device as the interface the input is read from (`f.path`). Still several: none,
/// rather than the wrong one's LEDs (DESIGN.md "Paired without asking first").
pub fn find_interface<'a>(
    f: &Fingerprint,
    found: &'a [LedInterface],
) -> Result<&'a LedInterface, Unreached> {
    pick(f, found).map(|(i, _)| i)
}

/// [`find_interface`], and how.
pub fn pick<'a>(
    f: &Fingerprint,
    found: &'a [LedInterface],
) -> Result<(&'a LedInterface, Pairing), Unreached> {
    let matching: Vec<&LedInterface> = (found.iter())
        .filter(|i| i.takes_leds() && same_device(f, i))
        .collect();
    let by_serial = |i: &&&LedInterface| f.serial.is_some() && i.serial == f.serial;
    match matching[..] {
        [] => return Err(Unreached::NotFound),
        [one] if by_serial(&&one) => return Ok((one, Pairing::Serial)),
        // Under another USB device than its input, both known: a twin's (one with no LED interface: G21).
        [one]
            if (input_parent(f, found).zip(one.parent.as_deref())).is_some_and(|(a, b)| a != b) =>
        {
            return Err(Unreached::NotFound);
        }
        [one] => return Ok((one, Pairing::OnlyOne)),
        _ => {}
    }
    if let Some(i) = matching.iter().find(by_serial) {
        return Ok((i, Pairing::Serial));
    }
    by_parent(f, found, &matching)
        .map(|i| (i, Pairing::UsbParent))
        .ok_or(Unreached::Ambiguous)
}

/// The USB-parent step alone, whatever the serial and however many share its USB IDs: what `led pair` checks on
/// the devices plugged in (the step [`pick`] only reaches with twins).
pub fn pair_by_parent<'a>(f: &Fingerprint, found: &'a [LedInterface]) -> Option<&'a LedInterface> {
    let candidates: Vec<&LedInterface> = (found.iter())
        .filter(|i| i.takes_leds() && i.vid == f.vid && i.pid == f.pid)
        .collect();
    by_parent(f, found, &candidates)
}

/// The USB device of the interface a device's input is read from: that interface found in the listing by its path
/// (DirectInput's and Windows' listing spell it alike, case aside), then its parent.
pub fn input_parent<'a>(f: &Fingerprint, found: &'a [LedInterface]) -> Option<&'a str> {
    let path = f.path.as_deref()?;
    (found.iter())
        .find(|i| i.path.eq_ignore_ascii_case(path))
        .and_then(|i| i.parent.as_deref())
}

/// Among `candidates`, the one LED interface under the same USB device as the input (`found`: the whole listing).
fn by_parent<'a>(
    f: &Fingerprint,
    found: &[LedInterface],
    candidates: &[&'a LedInterface],
) -> Option<&'a LedInterface> {
    let parent = input_parent(f, found)?;
    match (candidates.iter())
        .filter(|i| i.parent.as_deref() == Some(parent))
        .collect::<Vec<_>>()[..]
    {
        [one] => Some(one),
        _ => None,
    }
}

/// A brand whose LEDs we know: its LED control scheme, the LED side of core's brand entry
/// (`sidestick_core::brand::Brand`, matched on it). "A brand we know" elsewhere (a name, programs) is core's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedBrand {
    Virpil,
    /// The DualSense for now (DESIGN.md "LED control", "Sony").
    Sony,
    /// The Live. Its lights go over the serial port its inputs come from, held by `sidestick_input`: opened by the app,
    /// not by [`open`].
    Loupedeck,
}

impl LedBrand {
    pub const ALL: [LedBrand; 3] = [LedBrand::Virpil, LedBrand::Sony, LedBrand::Loupedeck];

    /// The brand of a USB vendor ID, if we know its LEDs.
    pub fn of(vid: u16) -> Option<LedBrand> {
        match Brand::of(vid)? {
            Brand::Virpil => Some(LedBrand::Virpil),
            Brand::Sony => Some(LedBrand::Sony),
            Brand::Loupedeck => Some(LedBrand::Loupedeck),
            _ => None,
        }
    }

    /// Its entry in core's brand list.
    pub fn brand(self) -> Brand {
        match self {
            LedBrand::Virpil => Brand::Virpil,
            LedBrand::Sony => Brand::Sony,
            LedBrand::Loupedeck => Brand::Loupedeck,
        }
    }

    pub fn vid(self) -> u16 {
        match self {
            LedBrand::Virpil => virpil::VIRPIL_VID,
            LedBrand::Sony => sony::SONY_VID,
            LedBrand::Loupedeck => LOUPEDECK_VID,
        }
    }
}

/// Its LEDs can be set: a model of a brand we know. Every Virpil device (the list of known models will tell the ones
/// without, later); a DualSense of Sony's.
pub fn has_leds(vid: u16, pid: u16) -> bool {
    match LedBrand::of(vid) {
        Some(LedBrand::Virpil) => true,
        Some(LedBrand::Sony) => sony::DUALSENSE_PIDS.contains(&pid),
        Some(LedBrand::Loupedeck) => pid == LOUPEDECK_LIVE_PID,
        None => false,
    }
}

/// Whether the device can follow the cockpit's brightness (DESIGN.md "Brightness", 5 and 6): a Loupedeck Live, a DualSense
/// (its lightbar). A Virpil's LEDs take 4 values per channel: they don't.
pub fn follows_brightness(vid: u16, pid: u16) -> bool {
    has_leds(vid, pid)
        && matches!(
            LedBrand::of(vid),
            Some(LedBrand::Sony | LedBrand::Loupedeck)
        )
}

/// The least an LED that follows the brightness shows (EDGE_CASES G26), 0 to 255 on its strongest channel; None: it
/// doesn't follow (a DualSense's player LEDs are on or off).
pub fn least(led: LedId) -> Option<u8> {
    match led {
        LedId::Loupedeck(LoupedeckLed::Round(_)) => Some(LEAST_ROUND),
        LedId::Sony(SonyLed::Lightbar) => Some(LEAST_LIGHTBAR),
        // A player LED, a Virpil's; a touch key: its screen is dimmed already (G30).
        _ => None,
    }
}

/// Tested in daylight; at night still to judge (DESIGN.md "Brightness", 3).
const LEAST_ROUND: u8 = 6;
const LEAST_LIGHTBAR: u8 = 6;

/// Every LED address a device of this model may have, in its own order (the canvas's; Find my LEDs walks them). None:
/// not a model whose LEDs we know.
pub fn addresses(vid: u16, pid: u16) -> Option<Vec<LedId>> {
    if !has_leds(vid, pid) {
        return None;
    }
    Some(match LedBrand::of(vid)? {
        LedBrand::Virpil => VirpilLed::all().into_iter().map(LedId::Virpil).collect(),
        LedBrand::Sony => SonyLed::DUALSENSE.into_iter().map(LedId::Sony).collect(),
        LedBrand::Loupedeck => LoupedeckLed::all().map(LedId::Loupedeck).collect(),
    })
}

/// Where a model's LEDs sit, when they never change ("Placed already", DESIGN.md "LED control", "Sony"): on the
/// canvas at once, movable and nameable as any, no Find my LEDs. A DualSense: the lightbar on top, the five player LEDs
/// in a row under it. A Loupedeck Live: its touch keys, four in a row, its round buttons in a row under them. None: found by the user (a Virpil device's LEDs depend on how it was built).
pub fn fixed_layout(vid: u16, pid: u16) -> Option<Vec<(LedId, (i32, i32))>> {
    match LedBrand::of(vid)? {
        LedBrand::Sony if has_leds(vid, pid) => Some(
            SonyLed::DUALSENSE
                .into_iter()
                .map(|led| {
                    let at = match led {
                        SonyLed::Lightbar => (2, 0),
                        SonyLed::Player(n) => (i32::from(n) - 1, 1),
                    };
                    (LedId::Sony(led), at)
                })
                .collect(),
        ),
        LedBrand::Loupedeck if has_leds(vid, pid) => Some(
            LoupedeckLed::all()
                .filter_map(|led| {
                    let at = match led {
                        LoupedeckLed::Round(n) => (i32::from(n), 3),
                        LoupedeckLed::Key(n) => {
                            let k = i32::from(n) - 9;
                            (2 + k % 4, k / 4)
                        }
                        // Lit through their key, never placed.
                        LoupedeckLed::Data(_) | LoupedeckLed::Ring(_) => return None,
                    };
                    Some((LedId::Loupedeck(led), at))
                })
                .collect(),
        ),
        _ => None,
    }
}

/// Every HID interface of the devices of a known brand plugged in, LED ones or not.
#[cfg(windows)]
pub fn interfaces() -> Vec<LedInterface> {
    crate::hid::interfaces(|vid| LedBrand::of(vid).is_some())
}

/// The models among these (USB vendor and product IDs) plugged in, each with its product name and how its LEDs are
/// known (DESIGN.md "LED control", unknown devices): the doctor asks about the unknown ones.
#[cfg(windows)]
pub fn led_models(
    models: &[(u16, u16)],
) -> Vec<((u16, u16), String, Option<crate::share::LedSupport>)> {
    crate::hid::led_models(models)
}

/// What a model's HID interfaces say, for its share: `None` when it isn't plugged in.
#[cfg(windows)]
pub fn share_device(vid: u16, pid: u16) -> Option<crate::share::ShareDevice> {
    crate::hid::share_device(vid, pid)
}

/// Opens the LEDs of the device this interface belongs to, by its brand's module. Refuses an interface that isn't
/// the one ([`LedInterface::takes_leds`]).
#[cfg(windows)]
pub fn open(interface: &LedInterface) -> Result<Box<dyn LedBackend + Send>, LedError> {
    match interface.brand() {
        Some(LedBrand::Virpil) => Ok(Box::new(virpil::VirpilLeds::open(interface)?)),
        Some(LedBrand::Sony) => Ok(Box::new(sony::SonyLeds::open(interface)?)),
        Some(LedBrand::Loupedeck) | None => Err(LedError::NotFound),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brand_by_its_vendor_id() {
        assert_eq!(LedBrand::of(0x3344), Some(LedBrand::Virpil));
        assert_eq!(LedBrand::of(0x054C), Some(LedBrand::Sony));
        assert!(has_leds(virpil::VIRPIL_VID, 0x4130));
        assert!(has_leds(0x054C, 0x0CE6), "a DualSense");
        assert!(!has_leds(0x054C, 0x09CC), "a DualShock 4: step 3");
        assert!(!has_leds(0x044F, 1));
        assert_eq!(LedBrand::of(0x231D), None, "VKB: a brand, no LEDs we drive");
        for b in LedBrand::ALL {
            assert_eq!(LedBrand::of(b.vid()), Some(b));
            assert!(
                b.brand().vids().contains(&b.vid()),
                "the same vendor ID as its entry"
            );
        }
    }

    #[test]
    fn a_dualsense_comes_placed_a_virpil_device_does_not() {
        let pad = fixed_layout(0x054C, 0x0CE6).unwrap();
        assert_eq!(pad.len(), 6);
        assert_eq!(pad[0], ("lightbar".parse().unwrap(), (2, 0)));
        assert_eq!(pad[5], ("player:5".parse().unwrap(), (4, 1)));
        let mut spots: Vec<_> = pad.iter().map(|(_, at)| *at).collect();
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), 6, "one LED per spot");
        assert_eq!(addresses(0x054C, 0x0CE6).unwrap().len(), 6);
        let deck = fixed_layout(0x2EC2, 0x0004).unwrap();
        let at = |led: &str| {
            deck.iter()
                .find(|(l, _)| *l == led.parse().unwrap())
                .unwrap()
                .1
        };
        assert_eq!((at("round:0"), at("round:7")), ((0, 3), (7, 3)));
        assert_eq!((at("key:9"), at("key:20")), ((2, 0), (5, 2)));
        assert!(least("round:1".parse().unwrap()).is_some());
        assert!(least("key:9".parse().unwrap()).is_none(), "G30");
        assert_eq!(addresses(0x2EC2, 0x0004).unwrap().len(), deck.len());
        assert!(fixed_layout(0x2EC2, 0x0006).is_none(), "a Live S");
        assert!(fixed_layout(0x3344, 0x4130).is_none());
        assert_eq!(addresses(0x3344, 0x4130).unwrap().len(), 54);
        assert!(
            fixed_layout(0x054C, 0x09CC).is_none(),
            "a DualShock 4: step 3"
        );
        assert!(addresses(0x044F, 1).is_none());
    }

    #[test]
    fn an_unknown_brand_never_takes_leds() {
        let i = LedInterface {
            path: "p".into(),
            vid: 0x044F,
            pid: 1,
            product: "Stick".into(),
            serial: None,
            usage_page: 0xFF00,
            usage: 1,
            output_len: 0,
            feature_len: 38,
            feature_reports: vec![(2, 38)],
            sent_pages: Vec::new(),
            parent: None,
        };
        assert!(!i.takes_leds());
        assert!(LedInterface { vid: 0x3344, ..i }.takes_leds());
    }

    /// A Virpil interface: its LED one (vendor page, report 2), or its input one (`input`).
    fn interface(path: &str, pid: u16, serial: Option<&str>) -> LedInterface {
        LedInterface {
            path: path.into(),
            vid: virpil::VIRPIL_VID,
            pid,
            product: "Stick".into(),
            serial: serial.map(str::to_string),
            usage_page: 0xFF00,
            usage: 1,
            output_len: 0,
            feature_len: 38,
            feature_reports: vec![(0x02, 38)],
            sent_pages: Vec::new(),
            parent: None,
        }
    }

    fn under(parent: &str, i: LedInterface) -> LedInterface {
        LedInterface {
            parent: Some(parent.into()),
            ..i
        }
    }

    fn input(path: &str, pid: u16) -> LedInterface {
        LedInterface {
            usage_page: 1,
            usage: 4,
            feature_len: 0,
            feature_reports: Vec::new(),
            sent_pages: Vec::new(),
            ..interface(path, pid, None)
        }
    }

    fn bound(pid: u16, serial: Option<&str>) -> Fingerprint {
        Fingerprint {
            vid: virpil::VIRPIL_VID,
            pid,
            name: "Stick".into(),
            serial: serial.map(str::to_string),
            interface: None,
            path: None,
            axes: Vec::new(),
            buttons: 0,
            hats: 0,
        }
    }

    fn read_at(path: &str, f: Fingerprint) -> Fingerprint {
        Fingerprint {
            path: Some(path.into()),
            ..f
        }
    }

    #[test]
    fn two_devices_with_the_same_ids_and_no_serial_get_no_leds() {
        let one = [interface("a", 0x4130, None)];
        let two = [interface("a", 0x4130, None), interface("b", 0x4130, None)];
        let other_pid = [interface("a", 0x4130, None), interface("b", 0x4131, None)];
        let f = bound(0x4130, None);
        assert_eq!(
            pick(&f, &one).map(|(i, h)| (&i.path[..], h)),
            Ok(("a", Pairing::OnlyOne))
        );
        assert_eq!(find_interface(&f, &two).err(), Some(Unreached::Ambiguous));
        assert_eq!(find_interface(&f, &other_pid).map(|i| &i.path[..]), Ok("a"));
        assert_eq!(find_interface(&f, &[]).err(), Some(Unreached::NotFound));
    }

    #[test]
    fn a_serial_tells_identical_devices_apart() {
        let two = [
            interface("a", 0x4130, Some("111")),
            interface("b", 0x4130, Some("222")),
        ];
        let f = bound(0x4130, Some("222"));
        assert_eq!(
            pick(&f, &two).map(|(i, h)| (&i.path[..], h)),
            Ok(("b", Pairing::Serial))
        );
        // The binding has no serial: either could be it.
        let f = bound(0x4130, None);
        assert_eq!(find_interface(&f, &two).err(), Some(Unreached::Ambiguous));
    }

    #[test]
    fn twins_without_a_serial_are_paired_by_their_usb_parent() {
        // Two Virpils, each an input interface (MI_00) and a LED one (MI_01) under its own USB device, listed
        // in any order (as `usb_tree_probe` showed them on a real PC).
        let found = [
            under(r"USB\B", interface(r"\\?\hid#b&mi_01", 0x4130, None)),
            under(r"USB\A", input(r"\\?\hid#a&mi_00", 0x4130)),
            under(r"USB\A", interface(r"\\?\hid#a&mi_01", 0x4130, None)),
            under(r"USB\B", input(r"\\?\hid#b&mi_00", 0x4130)),
        ];
        let a = read_at(r"\\?\HID#A&MI_00", bound(0x4130, None));
        let b = read_at(r"\\?\hid#b&mi_00", bound(0x4130, None));
        assert_eq!(
            pick(&a, &found).map(|(i, h)| (&i.path[..], h)),
            Ok((r"\\?\hid#a&mi_01", Pairing::UsbParent)),
            "DirectInput's path in capitals still finds its interface"
        );
        assert_eq!(
            find_interface(&b, &found).map(|i| &i.path[..]),
            Ok(r"\\?\hid#b&mi_01")
        );
        // `led pair`'s step alone, a serial or not.
        let with_serial = read_at(r"\\?\hid#b&mi_00", bound(0x4130, Some("9")));
        assert_eq!(
            pair_by_parent(&with_serial, &found).map(|i| &i.path[..]),
            Some(r"\\?\hid#b&mi_01")
        );
        assert_eq!(input_parent(&a, &found), Some(r"USB\A"));
    }

    #[test]
    fn twins_stay_unpaired_when_the_tree_cant_tell() {
        let led = |path, parent| under(parent, interface(path, 0x4130, None));
        let at_a = read_at("a0", bound(0x4130, None));
        // Its input interface isn't listed (a path from before a replug): no guess.
        let found = [led("a1", "A"), led("b1", "B")];
        assert_eq!(
            find_interface(&at_a, &found).err(),
            Some(Unreached::Ambiguous)
        );
        // Read from where nobody knows: no guess either.
        let found = [led("a1", "A"), led("b1", "B"), input("a0", 0x4130)];
        assert_eq!(
            find_interface(&at_a, &found).err(),
            Some(Unreached::Ambiguous)
        );
        // A tree that puts both under one parent (what a hub could do): none, rather than the wrong one.
        let found = [
            led("a1", "H"),
            led("b1", "H"),
            under("H", input("a0", 0x4130)),
        ];
        assert_eq!(
            find_interface(&at_a, &found).err(),
            Some(Unreached::Ambiguous)
        );
        // Its twin's LED interface is the only one left (its own gone, a firmware without LEDs): not its LEDs (G21).
        let found = [led("b1", "B"), under("A", input("a0", 0x4130))];
        assert_eq!(
            find_interface(&at_a, &found).err(),
            Some(Unreached::NotFound)
        );
        // The same, its parent unknown: the only one, as before.
        let found = [led("b1", "B"), input("a0", 0x4130)];
        assert_eq!(find_interface(&at_a, &found).map(|i| &i.path[..]), Ok("b1"));
        // Read from nowhere (no path in the fingerprint).
        let found = [led("a1", "A"), led("b1", "B")];
        assert_eq!(
            find_interface(&bound(0x4130, None), &found).err(),
            Some(Unreached::Ambiguous)
        );
    }

    #[test]
    fn a_dualsense_reads_and_lights_on_one_interface() {
        // Its LEDs are an output report of the interface its input comes from: two of them, each its own parent.
        let pad = |path: &str, parent: &str| LedInterface {
            vid: sony::SONY_VID,
            pid: 0x0CE6,
            usage_page: 1,
            usage: 5,
            output_len: 48,
            feature_len: 0,
            feature_reports: Vec::new(),
            sent_pages: Vec::new(),
            ..under(parent, interface(path, 0x0CE6, None))
        };
        let found = [pad("one", r"USB\P1"), pad("two", r"USB\P2")];
        assert!(found[0].takes_leds());
        let f = Fingerprint {
            vid: sony::SONY_VID,
            ..read_at("two", bound(0x0CE6, None))
        };
        assert_eq!(
            pick(&f, &found).map(|(i, h)| (&i.path[..], h)),
            Ok(("two", Pairing::UsbParent))
        );
    }
}
