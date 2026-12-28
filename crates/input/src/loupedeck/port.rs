//! The serial port, by Windows: which Loupedecks are plugged in, and one port open for reading and writing at once.

use std::time::Duration;

use windows::Win32::Devices::Communication::{
    COMMTIMEOUTS, DCB, GetCommState, NOPARITY, ONESTOPBIT, PURGE_RXCLEAR, PURGE_TXCLEAR, PurgeComm,
    SetCommState, SetCommTimeouts,
};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, HANDLE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{GUID, HRESULT, PCWSTR};

use super::pad;
use crate::{DeviceInfo, interface_from_path, parse_hardware_id};

/// `GUID_DEVINTERFACE_COMPORT`: every serial port.
pub(crate) const SERIAL_PORTS: GUID = GUID::from_u128(0x86E0D1E0_8089_11D0_9CE4_08003E301F73);

const VID: u16 = sidestick_core::brand::LOUPEDECK_VID;
const LIVE: u16 = sidestick_core::brand::LOUPEDECK_LIVE_PID;

/// The Loupedecks plugged in. Windows' list only: no port opened.
pub fn list() -> Vec<DeviceInfo> {
    let mut out = Vec::new();
    // SAFETY: the set is let go at the end; every structure carries its size, the detail's buffer as long as asked for.
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(
            Some(&SERIAL_PORTS),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        ) else {
            return out;
        };
        let mut data = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        let mut index = 0;
        while SetupDiEnumDeviceInterfaces(set, None, &SERIAL_PORTS, index, &mut data).is_ok() {
            index += 1;
            let mut len = 0;
            let _ = SetupDiGetDeviceInterfaceDetailW(set, &data, None, 0, Some(&mut len), None);
            // Of u32s: aligned as the structure wants.
            let mut buffer = vec![0u32; (len as usize).div_ceil(4).max(2)];
            let detail = buffer
                .as_mut_ptr()
                .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut device = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &data,
                Some(detail),
                len,
                None,
                Some(&mut device),
            )
            .is_err()
            {
                continue;
            }
            let path = PCWSTR((&raw const (*detail).DevicePath).cast());
            if let Ok(path) = path.to_string()
                && let Some(info) = describe(&path, || parent_id(device.DevInst))
            {
                out.push(info);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// A serial port as a device, when it's a Loupedeck's. `usb`: its USB device's ID, asked only then.
fn describe(path: &str, usb: impl FnOnce() -> Option<String>) -> Option<DeviceInfo> {
    let ids = parse_hardware_id(path)?;
    if (ids.vid, ids.pid) != (VID, LIVE) {
        return None;
    }
    Some(DeviceInfo {
        instance: path.to_string(),
        name: "Loupedeck Live".into(),
        product: "Loupedeck Live".into(),
        vid: VID,
        pid: LIVE,
        path: Some(path.to_string()),
        serial: usb().as_deref().and_then(serial_in),
        interface: interface_from_path(path),
        axes: pad::AXES.to_vec(),
        buttons: pad::BUTTONS,
        hats: 0,
    })
}

/// The serial number at the end of a USB device's ID (`USB\VID_2EC2&PID_0004\LDD2…`). One Windows made up for a device
/// without any holds a "&".
fn serial_in(usb: &str) -> Option<String> {
    let last = usb.rsplit('\\').next()?;
    (usb.matches('\\').count() == 2 && !last.is_empty() && !last.contains('&'))
        .then(|| last.to_string())
}

fn parent_id(device: u32) -> Option<String> {
    let mut parent = 0;
    let mut id = [0u16; 200];
    // SAFETY: plain out values, the buffer's length known by its type.
    unsafe {
        if CM_Get_Parent(&mut parent, device, 0) != CR_SUCCESS
            || CM_Get_Device_IDW(parent, &mut id, 0) != CR_SUCCESS
        {
            return None;
        }
    }
    let len = id.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&id[..len]))
}

/// Why a port didn't open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenError {
    /// Another program has it (Logitech's software).
    Busy,
    /// Not there (unplugged), or Windows refusing.
    Away,
}

/// The port failed: unplugged, or it stopped taking what we send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lost;

/// One port, open. A read is always under way in the background ([`Self::ready`] says when it brought something), so a
/// write never waits for one.
pub struct Port {
    file: HANDLE,
    read: Box<OVERLAPPED>,
    write: Box<OVERLAPPED>,
    buffer: Box<[u8; 4096]>,
    reading: bool,
}

impl Port {
    pub fn open(path: &str) -> Result<Port, OpenError> {
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        // SAFETY: a null-terminated path; the handles are the port's from here, let go in its drop.
        unsafe {
            let file = CreateFileW(
                PCWSTR(wide.as_ptr()),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
            .map_err(|e| match e.code() == HRESULT::from(ERROR_ACCESS_DENIED) {
                true => OpenError::Busy,
                false => OpenError::Away,
            })?;
            let mut port = Port {
                file,
                read: Box::default(),
                write: Box::default(),
                buffer: Box::new([0; 4096]),
                reading: false,
            };
            port.read.hEvent = event()?;
            port.write.hEvent = event()?;
            port.set_up().map_err(|_| OpenError::Away)?;
            Ok(port)
        }
    }

    fn set_up(&self) -> windows::core::Result<()> {
        let mut dcb = DCB {
            DCBlength: size_of::<DCB>() as u32,
            ..Default::default()
        };
        let timeouts = COMMTIMEOUTS {
            // A read ends as soon as there's a byte, with all that came.
            ReadIntervalTimeout: u32::MAX,
            ReadTotalTimeoutMultiplier: u32::MAX,
            ReadTotalTimeoutConstant: u32::MAX - 1,
            WriteTotalTimeoutMultiplier: 0,
            WriteTotalTimeoutConstant: 1000,
        };
        // SAFETY: our open port, structures of ours.
        unsafe {
            GetCommState(self.file, &mut dcb)?;
            dcb.BaudRate = 256_000;
            dcb.ByteSize = 8;
            dcb.Parity = NOPARITY;
            dcb.StopBits = ONESTOPBIT;
            // Binary, DTR and RTS on, no flow control.
            dcb._bitfield = 1 | 1 << 4 | 1 << 12;
            SetCommState(self.file, &dcb)?;
            SetCommTimeouts(self.file, &timeouts)?;
            PurgeComm(self.file, PURGE_RXCLEAR | PURGE_TXCLEAR)
        }
    }

    /// Signaled when the read under way ended: [`Self::take`] then.
    pub fn ready(&self) -> HANDLE {
        self.read.hEvent
    }

    /// Asks for what comes next, when no read is under way.
    pub fn ask(&mut self) -> Result<(), Lost> {
        if self.reading {
            return Ok(());
        }
        // SAFETY: the buffer and the OVERLAPPED are boxed and stay until the read ended (its drop waits for it).
        let r = unsafe {
            ReadFile(
                self.file,
                Some(&mut self.buffer[..]),
                None,
                Some(&mut *self.read),
            )
        };
        self.reading = started(r);
        self.reading.then_some(()).ok_or(Lost)
    }

    /// What the read that just ended brought.
    pub fn take(&mut self) -> Result<&[u8], Lost> {
        let mut n = 0;
        // SAFETY: the read started by `ask`, its event signaled.
        unsafe { GetOverlappedResult(self.file, &*self.read, &mut n, true) }.map_err(|_| {
            self.reading = false;
            Lost
        })?;
        self.reading = false;
        Ok(&self.buffer[..n as usize])
    }

    /// Sends it all, waiting for it (about 1 ms for a key's picture, a second at most).
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), Lost> {
        // SAFETY: `bytes` lives past the wait below: the write ended or was cancelled when this returns.
        unsafe {
            if !started(WriteFile(
                self.file,
                Some(bytes),
                None,
                Some(&mut *self.write),
            )) {
                return Err(Lost);
            }
            if WaitForSingleObject(self.write.hEvent, 1500) != WAIT_OBJECT_0 {
                let _ = CancelIoEx(self.file, Some(&*self.write));
            }
            let mut n = 0;
            GetOverlappedResult(self.file, &*self.write, &mut n, true).map_err(|_| Lost)?;
            (n as usize == bytes.len()).then_some(()).ok_or(Lost)
        }
    }
}

/// Whether a background read or write is under way (or ended at once: its event says so too).
fn started(r: windows::core::Result<()>) -> bool {
    match r {
        Ok(()) => true,
        Err(e) => e.code() == HRESULT::from(ERROR_IO_PENDING),
    }
}

fn event() -> Result<HANDLE, OpenError> {
    // SAFETY: no name, no attributes. Manual reset, as background reads and writes want.
    unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map_err(|_| OpenError::Away)
}

impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: the read under way is cancelled and waited for before its buffer goes; our own handles, closed once.
        unsafe {
            if self.reading {
                let _ = CancelIoEx(self.file, Some(&*self.read));
                let mut n = 0;
                let _ = GetOverlappedResult(self.file, &*self.read, &mut n, true);
            }
            let _ = CloseHandle(self.file);
            for e in [self.read.hEvent, self.write.hEvent] {
                if !e.is_invalid() {
                    let _ = CloseHandle(e);
                }
            }
        }
    }
}

/// How long [`super::hub`] waits between two tries at a port.
pub const TRY_EVERY: Duration = Duration::from_secs(1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loupedeck_is_told_from_the_other_ports() {
        let path = r"\\?\usb#vid_2ec2&pid_0004&mi_00#9&12345&0&0000#{86e0d1e0-8089-11d0-9ce4-08003e301f73}";
        let d = describe(path, || Some(r"USB\VID_2EC2&PID_0004\LDD0123".into())).unwrap();
        assert_eq!(
            (d.serial.as_deref(), d.interface),
            (Some("LDD0123"), Some(0))
        );
        assert_eq!((d.axes.len(), d.buttons, d.hats), (2, 38, 0));
        assert_eq!(d.instance, path);
        let other = r"\\?\usb#vid_2341&pid_0043#85#{86e0d1e0-8089-11d0-9ce4-08003e301f73}";
        assert!(describe(other, || None).is_none());
        assert!(describe(r"\\?\acpi#pnp0501#0#{…}", || None).is_none());
    }

    #[test]
    fn a_made_up_serial_is_none() {
        assert_eq!(serial_in(r"USB\VID_2EC2&PID_0004\9&3A4B5C6D&0&3"), None);
        assert_eq!(serial_in(r"USB\VID_2EC2&PID_0004"), None);
    }

    #[test]
    fn a_port_that_isnt_there_is_away() {
        assert_eq!(
            Port::open(r"\\?\usb#nothing#0#{86e0d1e0-8089-11d0-9ce4-08003e301f73}").err(),
            Some(OpenError::Away)
        );
    }
}
