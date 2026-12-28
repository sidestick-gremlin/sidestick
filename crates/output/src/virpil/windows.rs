//! Virpil LEDs on Windows: each device's vendor-defined HID interface, and `HidD_SetFeature` on it.
//!
//! Before anything is sent, the interface must say it is the one ([`super::takes_leds`]). An interface that
//! doesn't is listed, never written to. Windows wants a buffer as long as the longest feature report: ours goes
//! at its start, the rest zeros.

use std::ffi::c_void;

use sidestick_core::led::{Color, LedId};
use windows::Win32::Devices::HumanInterfaceDevice::{HidD_GetFeature, HidD_SetFeature};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};

use super::{REPORT_LEN, reset_report, set_reports};
use crate::brand::LedInterface;
use crate::hid::open;
use crate::led::{LedBackend, LedError};

/// Reads the interface's LED report (ID 2) as the device holds it now: a read, it changes nothing. For
/// diagnostics (`led probe`): what the device's firmware puts in it.
pub fn read_led_report(interface: &LedInterface) -> Result<Vec<u8>, LedError> {
    let handle = open(&interface.path, 0).ok_or(LedError::NotFound)?;
    let mut buffer = vec![0u8; usize::from(interface.feature_len.max(1))];
    buffer[0] = 0x02;
    let ok = unsafe {
        HidD_GetFeature(
            handle,
            buffer.as_mut_ptr() as *mut c_void,
            buffer.len() as u32,
        )
    };
    let error = windows::core::Error::from_thread();
    unsafe {
        let _ = CloseHandle(handle);
    }
    if ok {
        Ok(buffer)
    } else {
        Err(LedError::Refused(error.message().to_string()))
    }
}

/// The LEDs of one Virpil device, open for writing as long as this lives.
#[derive(Debug)]
pub struct VirpilLeds {
    handle: HANDLE,
    /// The buffer Windows wants: the longest feature report.
    buffer: Vec<u8>,
}

// The handle is only a kernel object number: any thread may use it, one at a time (`&mut self`).
unsafe impl Send for VirpilLeds {}

impl VirpilLeds {
    /// Opens the device's LED interface. Refuses any other one (`takes_leds`).
    pub fn open(interface: &LedInterface) -> Result<VirpilLeds, LedError> {
        if !super::takes_leds(interface) {
            return Err(LedError::NotFound);
        }
        let handle = open(&interface.path, (GENERIC_READ | GENERIC_WRITE).0).ok_or_else(|| {
            LedError::Refused(windows::core::Error::from_thread().message().to_string())
        })?;
        Ok(VirpilLeds {
            handle,
            buffer: vec![0; usize::from(interface.feature_len).max(REPORT_LEN)],
        })
    }

    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), LedError> {
        self.buffer.fill(0);
        self.buffer[..REPORT_LEN].copy_from_slice(report);
        let ok = unsafe {
            HidD_SetFeature(
                self.handle,
                self.buffer.as_ptr() as *const c_void,
                self.buffer.len() as u32,
            )
        };
        if ok {
            Ok(())
        } else {
            Err(LedError::Refused(
                windows::core::Error::from_thread().message().to_string(),
            ))
        }
    }
}

impl LedBackend for VirpilLeds {
    fn set(&mut self, changes: &[(LedId, Color)]) -> Result<(), LedError> {
        let mut leds = Vec::with_capacity(changes.len());
        for &(led, color) in changes {
            match led {
                LedId::Virpil(led) => leds.push((led, color)),
                other => return Err(LedError::WrongBrand(other)),
            }
        }
        for report in set_reports(&leds) {
            self.send(&report)?;
        }
        Ok(())
    }

    fn reset(&mut self) -> Result<(), LedError> {
        self.send(&reset_report())
    }
}

impl Drop for VirpilLeds {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}
