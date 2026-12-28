//! Sony's LEDs (DESIGN.md "LED control", Brands, "Sony"): the DualSense (PS5) over USB for now; the DualShock 4 (a
//! lightbar only, on a report of its own) is step 3.
//!
//! The DualSense takes one **output** report (ID 2, 48 bytes over USB) on its own game interface, the one Windows
//! reads its buttons from, opened shared. It sets the rumble, the triggers, the mic LED, the lightbar and the player
//! LEDs at once, each part only when its "valid" flag is set: we set only the lightbar's and the player LEDs', so
//! **the rumble, the triggers and the mic LED are never touched**. Layout from the Linux kernel's `hid-playstation`.
//!
//! The reports are built here, on every platform (tested anywhere); [`windows`] sends them.

use sidestick_core::led::{Color, SonyLed};

use crate::brand::LedInterface;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::SonyLeds;

/// Sony's USB vendor ID.
pub const SONY_VID: u16 = 0x054C;
/// The DualSense and the DualSense Edge.
pub const DUALSENSE_PIDS: [u16; 2] = [0x0CE6, 0x0DF2];
/// The DualSense's output report over USB, report ID included. Over Bluetooth it's longer (and needs a checksum):
/// not taken, USB only.
pub const REPORT_LEN: usize = 48;

const REPORT_ID: u8 = 0x02;
/// The generic desktop page and its gamepad usage: the game interface.
const GENERIC_DESKTOP: u16 = 0x01;
const GAMEPAD: u16 = 0x05;

// Byte offsets in the USB report (the report ID at 0).
const FLAGS1: usize = 2;
const FLAGS2: usize = 39;
const LIGHTBAR_SETUP: usize = 42;
const PLAYER_LEDS: usize = 44;
const LIGHTBAR: usize = 45;

/// `FLAGS1`: the lightbar's color is valid.
const LIGHTBAR_VALID: u8 = 0x04;
/// `FLAGS1`: the player LEDs are valid.
const PLAYERS_VALID: u8 = 0x10;
/// `FLAGS2`: the lightbar setup is valid.
const SETUP_VALID: u8 = 0x02;
/// The lightbar setup's "light out": the firmware's own blue fades out, the lightbar takes our colors.
const LIGHT_OUT: u8 = 0x02;

/// The plugged-in look a pad is handed back to (G20): it keeps no colors of its own. The Linux driver's blue.
pub const PLUGGED_IN_BLUE: Color = Color::rgb(0, 0, 128);

/// A DualSense's game interface over USB: the one we may send LED reports to.
pub fn takes_leds(i: &LedInterface) -> bool {
    i.vid == SONY_VID
        && DUALSENSE_PIDS.contains(&i.pid)
        && i.usage_page == GENERIC_DESKTOP
        && i.usage == GAMEPAD
        && usize::from(i.output_len) == REPORT_LEN
}

/// What a pad's LEDs show, as last sent: one report sets all the player LEDs at once, so the others are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    pub lightbar: Color,
    /// Bit 0 = player LED 1 (the left one). A real pad mirrors them: bit 0 or 4 lights LEDs 1 and 5,
    /// bit 1 or 3 LEDs 2 and 4, bit 2 LED 3 (kept as five LEDs).
    pub players: u8,
    /// The lightbar was set up ("light out", sent with its first color).
    pub set_up: bool,
}

impl Look {
    /// The plugged-in look (G20): the lightbar blue, the player LEDs off.
    pub const PLUGGED_IN: Look = Look {
        lightbar: PLUGGED_IN_BLUE,
        players: 0,
        set_up: false,
    };
}

/// The report that sets these LEDs over `look` (updated): only the parts named get their valid flag. A player LED is
/// on in any color but black. The lightbar's first color carries the one-time "light out" (as the probe of 2026-11-20
/// did, the way proven on a real pad): sent alone before a player LED, it faded the lightbar out. None when
/// nothing is named.
pub fn set_report(look: &mut Look, changes: &[(SonyLed, Color)]) -> Option<[u8; REPORT_LEN]> {
    let (mut lightbar, mut players) = (false, false);
    for &(led, color) in changes {
        match led {
            SonyLed::Lightbar => {
                look.lightbar = color;
                lightbar = true;
            }
            SonyLed::Player(n) if (1..=SonyLed::PLAYERS).contains(&n) => {
                let bit = 1 << (n - 1);
                if color == Color::OFF {
                    look.players &= !bit;
                } else {
                    look.players |= bit;
                }
                players = true;
            }
            SonyLed::Player(_) => {}
        }
    }
    if !(lightbar || players) {
        return None;
    }
    let mut r = report(look, lightbar, players);
    if lightbar && !look.set_up {
        r[FLAGS2] |= SETUP_VALID;
        r[LIGHTBAR_SETUP] = LIGHT_OUT;
        look.set_up = true;
    }
    Some(r)
}

/// The report that hands the pad back to its plugged-in look (G20).
pub fn reset_report() -> [u8; REPORT_LEN] {
    report(&Look::PLUGGED_IN, true, true)
}

fn report(look: &Look, lightbar: bool, players: bool) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    if lightbar {
        r[FLAGS1] |= LIGHTBAR_VALID;
        r[LIGHTBAR..LIGHTBAR + 3].copy_from_slice(&[
            look.lightbar.r,
            look.lightbar.g,
            look.lightbar.b,
        ]);
    }
    if players {
        r[FLAGS1] |= PLAYERS_VALID;
        r[PLAYER_LEDS] = look.players;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(pid: u16, usage: u16, output_len: u16) -> LedInterface {
        LedInterface {
            path: "p".into(),
            vid: SONY_VID,
            pid,
            product: "DualSense Wireless Controller".into(),
            serial: None,
            usage_page: GENERIC_DESKTOP,
            usage,
            output_len,
            feature_len: 64,
            feature_reports: Vec::new(),
            sent_pages: Vec::new(),
            parent: None,
        }
    }

    #[test]
    fn only_a_dualsense_over_usb_takes_leds() {
        assert!(takes_leds(&pad(0x0CE6, GAMEPAD, 48)));
        assert!(takes_leds(&pad(0x0DF2, GAMEPAD, 48)), "the Edge");
        assert!(!takes_leds(&pad(0x0CE6, GAMEPAD, 78)), "Bluetooth: later");
        assert!(!takes_leds(&pad(0x0CE6, 0x01, 48)));
        assert!(
            !takes_leds(&pad(0x09CC, GAMEPAD, 32)),
            "a DualShock 4: step 3"
        );
        assert!(!takes_leds(&LedInterface {
            vid: 0x3344,
            ..pad(0x0CE6, GAMEPAD, 48)
        }));
    }

    #[test]
    fn the_lightbar_alone_touches_nothing_else() {
        let mut look = Look::PLUGGED_IN;
        look.set_up = true;
        let r = set_report(&mut look, &[(SonyLed::Lightbar, Color::rgb(255, 128, 0))]).unwrap();
        assert_eq!(r[0], 0x02);
        assert_eq!(r[1], 0, "no rumble, no triggers");
        assert_eq!(r[FLAGS1], LIGHTBAR_VALID, "no mic LED, no player LEDs");
        assert!(
            r[3..45].iter().all(|&b| b == 0),
            "the motors and the rest stay zero"
        );
        assert_eq!(&r[45..48], &[255, 128, 0]);
    }

    #[test]
    fn player_leds_keep_each_other() {
        let mut look = Look::PLUGGED_IN;
        let on = Color::rgb(255, 255, 255);
        let r = set_report(
            &mut look,
            &[(SonyLed::Player(1), on), (SonyLed::Player(5), on)],
        )
        .unwrap();
        assert_eq!(r[FLAGS1], PLAYERS_VALID);
        assert_eq!(r[PLAYER_LEDS], 0b1_0001);
        assert_eq!(
            &r[45..48],
            &[0, 0, 0],
            "the lightbar's color isn't valid: left as it is"
        );
        // Any color but black is on; LED 1 off, 5 stays on.
        let r = set_report(
            &mut look,
            &[
                (SonyLed::Player(3), Color::rgb(0, 0, 10)),
                (SonyLed::Player(1), Color::OFF),
            ],
        )
        .unwrap();
        assert_eq!(r[PLAYER_LEDS], 0b1_0100);
        assert!(set_report(&mut look, &[]).is_none());
    }

    #[test]
    fn the_first_lightbar_color_sets_it_up_once() {
        let mut look = Look::PLUGGED_IN;
        let on = Color::rgb(255, 255, 255);
        let r = set_report(&mut look, &[(SonyLed::Player(3), on)]).unwrap();
        assert_eq!(
            r[FLAGS2], 0,
            "a player LED alone leaves the lightbar as it is"
        );
        let r = set_report(&mut look, &[(SonyLed::Lightbar, on)]).unwrap();
        assert_eq!(
            (r[FLAGS1], r[FLAGS2], r[LIGHTBAR_SETUP]),
            (LIGHTBAR_VALID, 0x02, 0x02)
        );
        let r = set_report(&mut look, &[(SonyLed::Lightbar, Color::OFF)]).unwrap();
        assert_eq!((r[FLAGS2], r[LIGHTBAR_SETUP]), (0, 0), "once");
    }

    #[test]
    fn handed_back_blue_with_the_player_leds_off() {
        let r = reset_report();
        assert_eq!(r[FLAGS1], LIGHTBAR_VALID | PLAYERS_VALID);
        assert_eq!(r[PLAYER_LEDS], 0);
        assert_eq!(&r[45..48], &[0, 0, 128]);
    }
}
