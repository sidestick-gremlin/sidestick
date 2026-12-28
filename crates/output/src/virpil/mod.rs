//! Virpil's LEDs (DESIGN.md "LED control", Brands), by HID feature reports straight to the device.
//!
//! The report (community documentation, Virpil Communicator, firmware 20210102 and later): 38 bytes,
//! `02`, the board, the command (an LED of that board), the color byte at each LED's own place
//! (`5 + number - 1`), `F0` last. Nothing else is ever sent: the same interface carries the device's
//! configuration.
//! Seen on a throttle (2026 firmware): one report sets every LED of its board that has a color
//! byte, and a place left at zero leaves its LED as it is. So we send one report per board per change,
//! whatever the number of LEDs (each report takes ~3 ms).
//!
//! The reports are built here, on every platform (tested anywhere); [`windows`] sends them.

use sidestick_core::led::{Board, Color, VirpilLed};

use crate::brand::LedInterface;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{VirpilLeds, read_led_report};

/// Virpil's USB vendor ID.
pub const VIRPIL_VID: u16 = 0x3344;
/// The length of Virpil's LED report, report ID included: the interface must say exactly this.
pub const REPORT_LEN: usize = 38;
/// The vendor-defined usage page of the interface that takes it.
pub const VENDOR_PAGE: u16 = 0xFF00;

const REPORT_ID: u8 = 0x02;
const TERMINATOR: u8 = 0xF0;
/// The "default board": with command 0, every LED back to what the device's own profile sets (G1).
const BOARD_DEFAULT: u8 = 0x64;

/// The one interface of a Virpil device we may send LED reports to: Virpil's vendor ID, usage page `FF00`, and a
/// feature report with ID 2 of [`REPORT_LEN`] bytes or one less (firmware 2026 says 37: the same interface also has
/// reports 3, 4 and 255, which we never touch).
pub fn takes_leds(i: &LedInterface) -> bool {
    i.vid == VIRPIL_VID
        && i.usage_page == VENDOR_PAGE
        && i.feature_reports.iter().any(|&(id, len)| {
            id == REPORT_ID && (REPORT_LEN - 1..=REPORT_LEN).contains(&usize::from(len))
        })
}

/// 0 ..= 255 → Virpil's 4 levels (off, ~30 %, ~60 %, full), the nearest one.
fn level(v: u8) -> u8 {
    ((u16::from(v) * 3 + 127) / 255) as u8
}

/// The color byte: `1 0 bb gg rr`.
pub fn color_byte(c: Color) -> u8 {
    0x80 | (level(c.b) << 4) | (level(c.g) << 2) | level(c.r)
}

fn board_byte(board: Board) -> u8 {
    match board {
        Board::AddOn => 0x65,
        Board::OnBoard => 0x66,
        Board::Slave => 0x67,
        Board::Extra => 0x68,
    }
}

/// Where each board's LEDs start in the command numbers (LED 1 = this + 1).
fn command_base(board: Board) -> u8 {
    match board {
        Board::AddOn => 0x00,
        Board::OnBoard => 0x04,
        Board::Slave => 0x18,
        Board::Extra => 0x2C,
    }
}

/// The reports that set these LEDs: one per board, in board order. `VirpilLed` only holds valid numbers
/// (`VirpilLed::from_str`), so each fits. The same LED twice: the last color wins.
pub fn set_reports(changes: &[(VirpilLed, Color)]) -> Vec<[u8; REPORT_LEN]> {
    let mut out = Vec::new();
    for board in Board::ALL {
        let mut leds = changes.iter().filter(|(l, _)| l.board == board).peekable();
        let Some((first, _)) = leds.peek() else {
            continue;
        };
        let mut r = [0u8; REPORT_LEN];
        r[0] = REPORT_ID;
        r[1] = board_byte(board);
        r[2] = command_base(board) + first.number;
        for (led, color) in leds {
            r[4 + usize::from(led.number)] = color_byte(*color);
        }
        r[REPORT_LEN - 1] = TERMINATOR;
        out.push(r);
    }
    out
}

/// The report that sets one LED.
pub fn set_report(led: VirpilLed, color: Color) -> [u8; REPORT_LEN] {
    set_reports(&[(led, color)])[0]
}

/// The report that puts every LED back to the device's default.
pub fn reset_report() -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    r[1] = BOARD_DEFAULT;
    r[REPORT_LEN - 1] = TERMINATOR;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn led(s: &str) -> VirpilLed {
        s.parse().unwrap()
    }

    fn interface(vid: u16, usage_page: u16, reports: &[(u8, u16)]) -> LedInterface {
        LedInterface {
            path: "p".into(),
            vid,
            pid: 0x4130,
            product: "Stick".into(),
            serial: None,
            usage_page,
            usage: 1,
            output_len: 0,
            feature_len: 38,
            feature_reports: reports.to_vec(),
            sent_pages: Vec::new(),
            parent: None,
        }
    }

    #[test]
    fn only_the_led_interface_takes_leds() {
        assert!(takes_leds(&interface(VIRPIL_VID, 0xFF00, &[(2, 38)])));
        // Firmware 2026 says 37, beside its other reports.
        assert!(takes_leds(&interface(
            VIRPIL_VID,
            0xFF00,
            &[(2, 37), (3, 2), (255, 64)]
        )));
        assert!(!takes_leds(&interface(VIRPIL_VID, 0x01, &[(2, 38)])));
        assert!(!takes_leds(&interface(VIRPIL_VID, 0xFF00, &[(2, 20)])));
        assert!(!takes_leds(&interface(VIRPIL_VID, 0xFF00, &[(3, 38)])));
        assert!(!takes_leds(&interface(0x054C, 0xFF00, &[(2, 38)])));
    }

    #[test]
    fn colors_take_the_nearest_level() {
        assert_eq!(color_byte(Color::OFF), 0x80);
        assert_eq!(color_byte(Color::rgb(255, 0, 0)), 0x83);
        assert_eq!(color_byte(Color::rgb(0, 255, 0)), 0x8C);
        assert_eq!(color_byte(Color::rgb(0, 0, 255)), 0xB0);
        assert_eq!(color_byte(Color::rgb(255, 255, 255)), 0xBF);
        // 0x40 ≈ 25 % → level 1, 0x80 ≈ 50 % → level 2.
        assert_eq!(color_byte(Color::rgb(0x40, 0x80, 0)), 0x80 | (2 << 2) | 1);
    }

    #[test]
    fn the_documented_sample() {
        // Virpil Communicator's README: on-board LED 1, off.
        let r = set_report(led("onboard:1"), Color::OFF);
        assert_eq!(&r[..6], &[0x02, 0x66, 0x05, 0x00, 0x00, 0x80]);
        assert!(r[6..37].iter().all(|&b| b == 0));
        assert_eq!(r[37], 0xF0);
    }

    #[test]
    fn every_board_has_its_commands() {
        assert_eq!(set_report(led("addon:4"), Color::OFF)[2], 0x04);
        assert_eq!(set_report(led("onboard:20"), Color::OFF)[2], 0x18);
        assert_eq!(set_report(led("slave:1"), Color::OFF)[2], 0x19);
        assert_eq!(set_report(led("slave:20"), Color::OFF)[2], 0x2C);
        assert_eq!(set_report(led("extra:10"), Color::OFF)[2], 0x36);
        // The color sits at the LED's own place.
        let r = set_report(led("onboard:15"), Color::rgb(255, 0, 0));
        assert_eq!(r[19], 0x83);
    }

    #[test]
    fn one_report_per_board() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 255, 0);
        let reports = set_reports(&[
            (led("slave:2"), red),
            (led("onboard:3"), red),
            (led("onboard:1"), green),
            (led("onboard:3"), green),
        ]);
        assert_eq!(reports.len(), 2);
        let onboard = reports[0];
        assert_eq!(&onboard[..3], &[0x02, 0x66, 0x07]);
        assert_eq!(onboard[5], 0x8C);
        assert_eq!(onboard[6], 0x00, "LED 2 is left as it is");
        assert_eq!(onboard[7], 0x8C, "the last color wins");
        assert_eq!(&reports[1][..3], &[0x02, 0x67, 0x1A]);
        assert_eq!(reports[1][6], 0x83);
        assert!(set_reports(&[]).is_empty());
    }

    #[test]
    fn reset() {
        let r = reset_report();
        assert_eq!(&r[..3], &[0x02, 0x64, 0x00]);
        assert_eq!(r[37], 0xF0);
    }
}
