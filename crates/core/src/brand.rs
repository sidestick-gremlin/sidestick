//! The brand entry (DESIGN.md "LED control", Brands, "A brand is more than its LED scheme"): one
//! entry per maker, all we know of it in one place: its USB vendor ID(s), its name (the home cards) and its programs,
//! each with what it means to us. A new brand is one entry here, not a hunt through the code.
//!
//! Its LED control scheme isn't here: `sidestick_output::brand::LedBrand` holds the brands whose LEDs we drive, matched
//! on the same vendor IDs (a brand without LEDs, VKB today, is an entry all the same).

use crate::screen::{ScreenId, Side, Third};

pub const LOUPEDECK_VID: u16 = 0x2EC2;
/// The Loupedeck Live, the model tested. The others speaking its language (the Live S, the CT, Razer's) join with
/// their own layout, once someone has one to try.
pub const LOUPEDECK_LIVE_PID: u16 = 0x0004;

/// A control panel we read over its own port, not a game controller: no game ever sees it (HidHide has nothing to hide) and
/// its strips are touched, with nothing to calibrate (IDEAS.md "The Loupedeck as an input device").
pub fn is_panel(vid: u16) -> bool {
    vid == LOUPEDECK_VID
}

/// The screens of a device we can write on (DESIGN.md "The Screen action"), row by row as they're on it; none for any other. The
/// Loupedeck Live's 18: three rows of four touch keys, between a third of its left strip and one of its right strip.
pub fn screens(vid: u16, pid: u16) -> impl Iterator<Item = ScreenId> {
    let live = (vid, pid) == (LOUPEDECK_VID, LOUPEDECK_LIVE_PID);
    ((0..).zip(Third::ALL))
        .filter(move |_| live)
        .flat_map(|(row, third)| {
            let keys = (9 + row * 4..13 + row * 4).map(ScreenId::Button);
            std::iter::once(ScreenId::Strip(Side::Left, third))
                .chain(keys)
                .chain([ScreenId::Strip(Side::Right, third)])
        })
}

/// Whether its buttons have a light of their own that we know by the button's number ([`crate::led::LoupedeckLed::of_button`]). A
/// stick's lights are only addresses: which button one is on, only its user knows.
pub fn buttons_lit(vid: u16, pid: u16) -> bool {
    (vid, pid) == (LOUPEDECK_VID, LOUPEDECK_LIVE_PID)
}

/// Whether a device can hum under the finger ("Buzz on each key").
pub fn can_buzz(vid: u16, pid: u16) -> bool {
    (vid, pid) == (LOUPEDECK_VID, LOUPEDECK_LIVE_PID)
}

/// A device maker we know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Brand {
    Virpil,
    Vkb,
    Thrustmaster,
    Logitech,
    Saitek,
    Microsoft,
    Sony,
    Loupedeck,
}

/// What one of a brand's programs means to us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// It has a window but is never a game (game detection, `link`).
    NotAGame,
    /// It sets the device's LEDs too, so it may fight us over them (EDGE_CASES G2: the doctor's "LED tools running").
    SetsLeds,
    /// It saves settings to the device or flashes its firmware, which restarts it: a dropout while it's in front isn't
    /// counted (EDGE_CASES D25).
    RestartsDevice,
}

/// One of a brand's programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    /// Its exe name, as Windows lists it (compared without case).
    pub exe: &'static str,
    pub roles: &'static [Role],
}

impl Program {
    pub fn has(&self, role: Role) -> bool {
        self.roles.contains(&role)
    }

    /// This exe name is this program's (Windows names aren't case-sensitive).
    pub fn is(&self, exe: &str) -> bool {
        self.exe.eq_ignore_ascii_case(exe)
    }
}

/// Virpil's programs: VPC_JOY_SETUP.exe configures a device, saves to it and flashes its firmware
/// (no updater of its own); VPC_LED_Control.exe sets the LEDs.
const VIRPIL_PROGRAMS: &[Program] = &[
    Program {
        exe: "VPC_JOY_SETUP.exe",
        roles: &[Role::NotAGame, Role::SetsLeds, Role::RestartsDevice],
    },
    Program {
        exe: "VPC_LED_Control.exe",
        roles: &[Role::SetsLeds],
    },
];

impl Brand {
    pub const ALL: [Brand; 8] = [
        Brand::Virpil,
        Brand::Vkb,
        Brand::Thrustmaster,
        Brand::Logitech,
        Brand::Saitek,
        Brand::Microsoft,
        Brand::Sony,
        Brand::Loupedeck,
    ];

    /// The maker of a device, from its USB vendor ID. None: a maker we don't know.
    pub fn of(vid: u16) -> Option<Brand> {
        Brand::ALL.into_iter().find(|b| b.vids().contains(&vid))
    }

    /// Its USB vendor IDs.
    pub fn vids(self) -> &'static [u16] {
        match self {
            Brand::Virpil => &[0x3344],
            Brand::Vkb => &[0x231D],
            Brand::Thrustmaster => &[0x044F],
            Brand::Logitech => &[0x046D],
            Brand::Saitek => &[0x06A3],
            Brand::Microsoft => &[0x045E],
            Brand::Sony => &[0x054C],
            Brand::Loupedeck => &[LOUPEDECK_VID],
        }
    }

    /// Its name, for the home cards (a name, never a logo: DESIGN.md "GUI", use case 3). A brand name, never
    /// translated.
    pub fn name(self) -> &'static str {
        match self {
            Brand::Virpil => "Virpil",
            Brand::Vkb => "VKB",
            Brand::Thrustmaster => "Thrustmaster",
            Brand::Logitech => "Logitech",
            Brand::Saitek => "Saitek",
            Brand::Microsoft => "Microsoft",
            Brand::Sony => "Sony",
            Brand::Loupedeck => "Loupedeck",
        }
    }

    /// Its programs we know of.
    pub fn programs(self) -> &'static [Program] {
        match self {
            Brand::Virpil => VIRPIL_PROGRAMS,
            _ => &[],
        }
    }

    /// Its programs with that role.
    pub fn programs_with(self, role: Role) -> impl Iterator<Item = &'static Program> {
        self.programs().iter().filter(move |p| p.has(role))
    }
}

/// Every brand's programs with that role, with their brand.
pub fn programs_with(role: Role) -> impl Iterator<Item = (Brand, &'static Program)> {
    (Brand::ALL.into_iter()).flat_map(move |b| b.programs_with(role).map(move |p| (b, p)))
}

/// The brand whose program this exe is, if it has that role.
pub fn whose(exe: &str, role: Role) -> Option<Brand> {
    programs_with(role).find(|(_, p)| p.is(exe)).map(|(b, _)| b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_vid_finds_its_brand_and_no_vid_is_shared() {
        for b in Brand::ALL {
            for &vid in b.vids() {
                assert_eq!(Brand::of(vid), Some(b));
            }
        }
        assert_eq!(Brand::of(0x3344), Some(Brand::Virpil));
        assert_eq!(Brand::of(0x054C), Some(Brand::Sony));
        assert_eq!(Brand::of(0x1234), None);
    }

    #[test]
    fn a_loupedecks_screens_are_listed_as_they_sit() {
        let all: Vec<String> = (screens(LOUPEDECK_VID, LOUPEDECK_LIVE_PID))
            .map(|s| s.to_string())
            .collect();
        assert_eq!(all.len(), 18);
        assert_eq!(
            (&*all[0], &*all[1], &*all[4]),
            ("left strip, top", "button 9", "button 12")
        );
        assert_eq!(
            (&*all[5], &*all[16], &*all[17]),
            ("right strip, top", "button 20", "right strip, bottom")
        );
        assert_eq!(screens(0x3344, 1).count(), 0);
    }

    #[test]
    fn only_virpils_configurator_restarts_a_device() {
        assert_eq!(
            whose("vpc_joy_setup.exe", Role::RestartsDevice),
            Some(Brand::Virpil),
            "any case"
        );
        assert_eq!(whose("VPC_LED_Control.exe", Role::RestartsDevice), None);
        assert_eq!(
            whose("VPC_LED_Control.exe", Role::SetsLeds),
            Some(Brand::Virpil)
        );
        assert_eq!(whose("notepad.exe", Role::RestartsDevice), None);
    }
}
