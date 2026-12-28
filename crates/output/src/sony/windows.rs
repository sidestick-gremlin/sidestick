//! A DualSense's LEDs on Windows: its game interface, opened shared (DirectInput and the games keep reading it), and
//! an output report written to it with `WriteFile` (as the Linux driver and hidapi do). `HidD_SetOutputReport` (the
//! control pipe) is refused by the pad (COMMUNITY.md).

use sidestick_core::led::{Color, LedId};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::WriteFile;

use super::{Look, REPORT_LEN, reset_report, set_report};
use crate::brand::LedInterface;
use crate::hid::open;
use crate::led::{LedBackend, LedError};

/// The LEDs of one DualSense, open for writing as long as this lives.
#[derive(Debug)]
pub struct SonyLeds {
    handle: HANDLE,
    /// What its LEDs show, as last sent (the player LEDs go in one byte), and whether the lightbar was set up.
    look: Look,
}

// The handle is only a kernel object number: any thread may use it, one at a time (`&mut self`).
unsafe impl Send for SonyLeds {}

impl SonyLeds {
    /// Opens the pad's game interface. Refuses any other one (`takes_leds`).
    pub fn open(interface: &LedInterface) -> Result<SonyLeds, LedError> {
        if !super::takes_leds(interface) {
            return Err(LedError::NotFound);
        }
        let handle = open(&interface.path, (GENERIC_READ | GENERIC_WRITE).0).ok_or_else(|| {
            LedError::Refused(windows::core::Error::from_thread().message().to_string())
        })?;
        Ok(SonyLeds {
            handle,
            look: Look::PLUGGED_IN,
        })
    }

    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), LedError> {
        let mut written = 0u32;
        unsafe { WriteFile(self.handle, Some(report), Some(&mut written), None) }
            .map_err(|e| LedError::Refused(e.message().to_string()))?;
        // A short write is a report the pad never got whole.
        if written as usize != REPORT_LEN {
            return Err(LedError::Refused(format!(
                "{written} of {REPORT_LEN} bytes written"
            )));
        }
        Ok(())
    }
}

impl LedBackend for SonyLeds {
    fn set(&mut self, changes: &[(LedId, Color)]) -> Result<(), LedError> {
        let mut leds = Vec::with_capacity(changes.len());
        for &(led, color) in changes {
            match led {
                LedId::Sony(led) => leds.push((led, color)),
                other => return Err(LedError::WrongBrand(other)),
            }
        }
        let mut look = self.look;
        let Some(report) = set_report(&mut look, &leds) else {
            return Ok(());
        };
        self.send(&report)?;
        self.look = look;
        Ok(())
    }

    fn reset(&mut self) -> Result<(), LedError> {
        self.send(&reset_report())?;
        // Set up still: the firmware's own blue is out of the way for good.
        self.look = Look {
            set_up: self.look.set_up,
            ..Look::PLUGGED_IN
        };
        Ok(())
    }
}

impl Drop for SonyLeds {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
