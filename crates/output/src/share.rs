//! The unknown LED device's share (DESIGN.md "LED control", unknown devices, "Filled in"): what a device's HID
//! interfaces say about themselves, as the plain text the user sees in full before it goes. Read only, nothing
//! personal: no serial, no path, no name of the user's. Pure: tested anywhere; [`crate::hid`] reads it on Windows.
//!
//! In English, as the crash file: it's data for us, not a sentence of the app.
//!
//! Windows never hands out an interface's raw report descriptor: it keeps its own description of it (the "preparsed
//! data", what `HidD_GetPreparsedData` returns), which holds every report, usage and field. That goes as it is, in hex:
//! hidapi's tools rebuild the descriptor from it (`hid_winapi_descriptor_reconstruct`).

use std::fmt::Write as _;

/// How a model's LEDs are known, from its HID interfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedSupport {
    /// A brand with a module of ours.
    Brand,
    /// HID LampArray (usage page 0x59): it describes its own LEDs.
    Standard,
    /// Output or feature fields on a vendor page, no module: it might have LEDs (EDGE_CASES G24: wherever they sit,
    /// a vendor collection of their own or the game controller's own).
    Unknown,
}

/// HID LampArray's usage page.
pub const LAMP_ARRAY_PAGE: u16 = 0x59;
/// Usage pages from here up are the vendor's own.
pub const VENDOR_PAGES: u16 = 0xFF00;

/// A vendor's own usage page: `FF00` and up, or `00FF` (Winwing writes its vendor page that way: the PAP-3's share,
/// G24). Never force feedback (`0F`) or a keyboard's LEDs (`08`).
pub fn is_vendor_page(page: u16) -> bool {
    page >= VENDOR_PAGES || page == 0x00FF
}

/// What one interface of a device says: its collection's usage page, and the pages of the fields it takes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InterfaceFacts {
    pub usage_page: u16,
    /// The usage page of every output and feature field (what can be sent to it), each once.
    pub sent_pages: Vec<u16>,
}

/// A model's LEDs, sorted from its interfaces: `None` when nothing in them could drive an LED.
pub fn led_support(has_brand: bool, interfaces: &[InterfaceFacts]) -> Option<LedSupport> {
    if has_brand {
        return Some(LedSupport::Brand);
    }
    if interfaces.iter().any(|i| i.usage_page == LAMP_ARRAY_PAGE) {
        return Some(LedSupport::Standard);
    }
    // By the fields, not the collection's label (G24): the VelocityOne's and the PAP-3's sit inside their game
    // controller's collection.
    (interfaces.iter())
        .flat_map(|i| &i.sent_pages)
        .any(|&page| is_vendor_page(page))
        .then_some(LedSupport::Unknown)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReportKind {
    Input,
    Output,
    Feature,
}

impl ReportKind {
    fn word(self) -> &'static str {
        match self {
            ReportKind::Input => "input",
            ReportKind::Output => "output",
            ReportKind::Feature => "feature",
        }
    }
}

/// One HID interface, as it goes in the share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShareInterface {
    /// The USB interface number (`MI_01`), on a composite device.
    pub mi: Option<u8>,
    pub usage_page: u16,
    pub usage: u16,
    /// Each report: its kind and ID, in that order (their sizes: [`Self::longest`]; counted from the fields, a
    /// report's own size would be a guess, the vendor's padding not in them).
    pub reports: Vec<(ReportKind, u8)>,
    /// The usage page of every output and feature field, each once.
    pub sent_pages: Vec<u16>,
    /// The longest input, output and feature report, as Windows sends and takes them.
    pub longest: [u16; 3],
    /// Windows' description of the interface (its preparsed data), as it is.
    pub preparsed: Vec<u8>,
}

/// A device, as it goes in the share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShareDevice {
    pub product: String,
    pub vid: u16,
    pub pid: u16,
    /// The device's release number (USB `bcdDevice`): its firmware version, usually.
    pub version: u16,
    pub support: Option<LedSupport>,
    pub interfaces: Vec<ShareInterface>,
}

/// The share's text: what the dialog shows in full, then goes by email or the clipboard. `app` is our version,
/// `date` today's ("2026-11-23").
pub fn text(device: &ShareDevice, app: &str, date: &str) -> String {
    let mut t = String::new();
    let _ = writeln!(t, "SideStick: a device's LED details");
    let _ = writeln!(t, "SideStick {app} · {date}");
    let _ = writeln!(t);
    let _ = writeln!(t, "Device     {}", device.product);
    let _ = writeln!(
        t,
        "USB        vendor {:04X} · product {:04X}",
        device.vid, device.pid
    );
    let _ = writeln!(t, "Firmware   {}", version(device.version));
    let sorted = match device.support {
        Some(LedSupport::Brand) => "a brand we know",
        Some(LedSupport::Standard) => "standard LEDs (HID LampArray)",
        Some(LedSupport::Unknown) => "vendor-defined (no standard LEDs)",
        None => "nothing that drives LEDs",
    };
    let _ = writeln!(t, "Sorted as  {sorted}");
    for i in &device.interfaces {
        let _ = writeln!(t);
        let mi =
            i.mi.map_or("one interface".to_string(), |n| format!("MI_{n:02X}"));
        let page = match i.usage_page {
            LAMP_ARRAY_PAGE => " (LampArray)",
            p if is_vendor_page(p) => " (vendor-defined)",
            _ => "",
        };
        let _ = writeln!(
            t,
            "Interface  {mi} · usage page {:04X}{page} · usage {:04X}",
            i.usage_page, i.usage
        );
        let mut first = true;
        for kind in [ReportKind::Input, ReportKind::Output, ReportKind::Feature] {
            let of_kind: Vec<String> = (i.reports.iter())
                .filter(|(k, _)| *k == kind)
                .map(|(_, id)| id.to_string())
                .collect();
            if of_kind.is_empty() {
                continue;
            }
            let head = if first { "Reports   " } else { "          " };
            first = false;
            let _ = writeln!(t, "{head} {} {}", kind.word(), of_kind.join(", "));
        }
        if first {
            let _ = writeln!(t, "Reports    none");
        }
        if !i.sent_pages.is_empty() {
            let pages: Vec<String> = (i.sent_pages.iter())
                .map(|&p| match p {
                    p if is_vendor_page(p) => format!("{p:04X} (vendor-defined)"),
                    p => format!("{p:04X}"),
                })
                .collect();
            let _ = writeln!(t, "Sent on    usage page {}", pages.join(", "));
        }
        let [input, output, feature] = i.longest;
        let _ = writeln!(
            t,
            "Longest    input {input} · output {output} · feature {feature} bytes"
        );
        let _ = writeln!(
            t,
            "Windows' description (preparsed data, {} bytes)",
            i.preparsed.len()
        );
        for line in i.preparsed.chunks(16) {
            let hex: Vec<String> = line.iter().map(|b| format!("{b:02X}")).collect();
            let _ = writeln!(t, "{}", hex.join(" "));
        }
    }
    t
}

/// A sample device, for the pretend switch's "Mystery panel" (dev builds): its dialog tried without one.
pub fn sample() -> ShareDevice {
    ShareDevice {
        product: "Mystery panel".into(),
        vid: 0x044F,
        pid: 0xB687,
        version: 0x0107,
        support: Some(LedSupport::Unknown),
        interfaces: vec![ShareInterface {
            mi: Some(1),
            usage_page: 0xFF00,
            usage: 1,
            reports: vec![
                (ReportKind::Input, 1),
                (ReportKind::Output, 2),
                (ReportKind::Feature, 3),
            ],
            sent_pages: vec![0xFF00],
            longest: [64, 64, 32],
            preparsed: (0..=255).collect(),
        }],
    }
}

/// `bcdDevice` as a version: 0x0107 → "1.07".
fn version(bcd: u16) -> String {
    format!("{:X}.{:02X}", bcd >> 8, bcd & 0xFF)
}

/// The email's subject: the reports' prefix, then the device (DESIGN.md "Releases and reporting", point 5).
pub fn subject(product: &str, vid: u16, pid: u16) -> String {
    format!("[SideStick report] LED details: {product} ({vid:04X}:{pid:04X})")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(usage_page: u16, sent_pages: &[u16]) -> InterfaceFacts {
        InterfaceFacts {
            usage_page,
            sent_pages: sent_pages.to_vec(),
        }
    }

    #[test]
    fn a_model_sorted_by_its_interfaces() {
        let stick = facts(0x01, &[]);
        let vendor = facts(0xFF00, &[0xFF00]);
        assert_eq!(
            led_support(true, std::slice::from_ref(&stick)),
            Some(LedSupport::Brand)
        );
        assert_eq!(
            led_support(
                false,
                &[stick.clone(), facts(0x59, &[0x59]), vendor.clone()]
            ),
            Some(LedSupport::Standard),
            "LampArray first: it works"
        );
        assert_eq!(
            led_support(false, &[stick.clone(), vendor]),
            Some(LedSupport::Unknown)
        );
        assert_eq!(
            led_support(false, &[stick.clone(), facts(0xFF00, &[])]),
            None,
            "a vendor collection with no report to send: nothing to drive"
        );
        assert_eq!(led_support(false, &[stick]), None);
    }

    #[test]
    fn vendor_fields_ask_wherever_they_sit() {
        // A tester's shares (2026-12-09, crates/output/tests/data): both "nothing that drives LEDs" before G24.
        // VelocityOne Flight: the yoke (MI_00) takes output report 3 on page FF00 inside its joystick collection;
        // the throttle quadrant (MI_01) takes nothing.
        let yoke = facts(0x01, &[0xFF00]);
        let quadrant = facts(0x01, &[]);
        assert_eq!(
            led_support(false, &[yoke, quadrant.clone()]),
            Some(LedSupport::Unknown)
        );
        assert_eq!(led_support(false, std::slice::from_ref(&quadrant)), None);
        // Winwing PAP-3: output reports 2 and 240 on page 00FF, inside its game controller's collection.
        assert_eq!(
            led_support(false, &[facts(0x01, &[0x00FF])]),
            Some(LedSupport::Unknown)
        );
        // Never asked: force feedback (0F), a keyboard's LEDs (08), a standard page next to them.
        let wheel = facts(0x01, &[0x01, 0x0F]);
        assert_eq!(led_support(false, std::slice::from_ref(&wheel)), None);
        assert_eq!(led_support(false, &[facts(0x01, &[0x08])]), None);
        // A vendor field beside force feedback still asks.
        assert_eq!(
            led_support(false, &[facts(0x01, &[0x0F, 0xFF42])]),
            Some(LedSupport::Unknown)
        );
        assert!(is_vendor_page(0x00FF) && is_vendor_page(0xFFFF));
        assert!(!is_vendor_page(0x0F) && !is_vendor_page(0x08) && !is_vendor_page(0x0100));
    }

    #[test]
    fn the_share_says_it_all_and_nothing_personal() {
        let device = ShareDevice {
            product: "TWCS Throttle".into(),
            vid: 0x044F,
            pid: 0xB687,
            version: 0x0107,
            support: Some(LedSupport::Unknown),
            interfaces: vec![ShareInterface {
                mi: Some(1),
                usage_page: 0xFF00,
                usage: 1,
                reports: vec![
                    (ReportKind::Input, 1),
                    (ReportKind::Output, 2),
                    (ReportKind::Feature, 3),
                    (ReportKind::Feature, 255),
                ],
                sent_pages: vec![0x08, 0xFF00],
                longest: [64, 64, 130],
                preparsed: (0..18).collect(),
            }],
        };
        let t = text(&device, "0.9.0", "2026-11-23");
        assert!(t.starts_with("SideStick: a device's LED details\nSideStick 0.9.0 · 2026-11-23\n"));
        for line in [
            "Device     TWCS Throttle",
            "USB        vendor 044F · product B687",
            "Firmware   1.07",
            "Sorted as  vendor-defined (no standard LEDs)",
            "Interface  MI_01 · usage page FF00 (vendor-defined) · usage 0001",
            "Reports    input 1",
            "           output 2",
            "           feature 3, 255",
            "Sent on    usage page 0008, FF00 (vendor-defined)",
            "Longest    input 64 · output 64 · feature 130 bytes",
            "Windows' description (preparsed data, 18 bytes)",
            "00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F",
            "10 11",
        ] {
            assert!(t.lines().any(|l| l == line), "{line:?} in\n{t}");
        }
        assert_eq!(
            subject("TWCS Throttle", 0x044F, 0xB687),
            "[SideStick report] LED details: TWCS Throttle (044F:B687)"
        );
    }
}
