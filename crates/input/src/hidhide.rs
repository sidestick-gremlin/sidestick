//! HidHide, from the outside (EDGE_CASES D5).
//!
//! Today we don't read HidHide's own settings (that comes with the doctor: reading them needs no admin rights,
//! DESIGN.md "The doctor (Valentino)"). What we do:
//! - ask Windows whether the HidHide service is installed and running;
//! - list the game controllers Windows has (Plug and Play), and compare with what DirectInput shows us. A
//!   controller Windows has but we can't see is hidden from this app: its exe isn't on HidHide's whitelist.

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_PRESENT, GUID_DEVCLASS_HIDCLASS, SP_DEVINFO_DATA, SPDRP_HARDWAREID,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceRegistryPropertyW,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceStatus, SC_MANAGER_CONNECT,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_STATUS,
};
use windows::core::{PCWSTR, w};

use crate::{UsbIds, parse_hardware_id};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    NotInstalled,
    /// Installed, but its driver isn't running: it hides nothing.
    Stopped,
    Running,
}

/// Whether HidHide is installed and running (its driver service, as Windows reports it).
pub fn status() -> Status {
    unsafe {
        let Ok(manager) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return Status::NotInstalled;
        };
        let status = match OpenServiceW(manager, w!("HidHide"), SERVICE_QUERY_STATUS) {
            Ok(service) => {
                let mut s = SERVICE_STATUS::default();
                let running = QueryServiceStatus(service, &mut s).is_ok()
                    && s.dwCurrentState == SERVICE_RUNNING;
                let _ = CloseServiceHandle(service);
                if running {
                    Status::Running
                } else {
                    Status::Stopped
                }
            }
            Err(_) => Status::NotInstalled,
        };
        let _ = CloseServiceHandle(manager);
        status
    }
}

/// The game controllers (joysticks, gamepads, multi-axis controllers) Windows has right now, hidden or not.
pub fn present_game_controllers() -> Vec<UsbIds> {
    let mut out = Vec::new();
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(
            Some(&GUID_DEVCLASS_HIDCLASS),
            PCWSTR::null(),
            None,
            DIGCF_PRESENT,
        ) else {
            return out;
        };
        let mut info = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let mut index = 0;
        while SetupDiEnumDeviceInfo(set, index, &mut info).is_ok() {
            index += 1;
            let mut buffer = [0u8; 2048];
            if SetupDiGetDeviceRegistryPropertyW(
                set,
                &info,
                SPDRP_HARDWAREID,
                None,
                Some(&mut buffer),
                None,
            )
            .is_err()
            {
                continue;
            }
            let ids = multi_string(&buffer);
            // Generic desktop page (1): joystick (4), gamepad (5), multi-axis controller (8).
            let controller = ids.iter().any(|id| {
                ["UP:0001_U:0004", "UP:0001_U:0005", "UP:0001_U:0008"]
                    .iter()
                    .any(|usage| id.to_ascii_uppercase().contains(usage))
            });
            if controller && let Some(usb) = ids.iter().find_map(|id| parse_hardware_id(id)) {
                out.push(usb);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// A REG_MULTI_SZ: UTF-16 strings, each ending with a NUL, the list with an empty one.
fn multi_string(bytes: &[u8]) -> Vec<String> {
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    wide.split(|&c| c == 0)
        .take_while(|s| !s.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// HidHide's own settings, read through its driver with no admin rights and no consent dialog (DESIGN.md "The
/// doctor", point 7: only the "get" requests, never the "set" ones).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Its "hide" switch is on.
    pub active: bool,
    /// The programs it lets see hidden devices: full image paths, as Windows' device paths
    /// (`\Device\HarddiskVolume3\…\SideStick.exe`).
    pub whitelist: Vec<String>,
    /// The devices it hides: device instance paths (`HID\VID_3344&PID_43F4&MI_00\…`, or the USB parent's).
    pub blacklist: Vec<String>,
}

impl Config {
    /// Whether this process's exe is on the whitelist. Its path asked from Windows in HidHide's own form
    /// (`\Device\HarddiskVolume3\…`), not rebuilt from `current_exe()`: a subst drive, a network share or a
    /// junction would give another path than the one HidHide keeps.
    pub fn whitelists_us(&self) -> bool {
        let Some(ours) = own_image_path() else {
            return false;
        };
        self.whitelists(&ours)
    }

    /// Whether this image path (Windows' device form) is on the whitelist.
    pub fn whitelists(&self, image: &str) -> bool {
        self.whitelist.iter().any(|p| p.eq_ignore_ascii_case(image))
    }

    /// Whether it hides a device with these USB IDs: an instance path on its blacklist names them (the HID
    /// interface, or the USB device above it). By IDs, not by instance: a device hidden from us has no path we know.
    pub fn hides(&self, vid: u16, pid: u16, interface: Option<u8>) -> bool {
        self.blacklist
            .iter()
            .any(|path| names_ids(path, vid, pid, interface))
    }

    /// An entry on its list names no IDs we can read: a device not found on it may still be hidden, so "not hidden"
    /// isn't sure (DESIGN.md "The doctor", HidHide (7): red only on a sure reading; EDGE_CASES D27).
    pub fn has_unread_entries(&self) -> bool {
        self.blacklist
            .iter()
            .any(|p| parse_hardware_id(p).is_none())
    }
}

/// An instance path names these USB IDs: `VID_3344&PID_43F4`, with `MI_00` matching the interface when the path has one.
/// Bluetooth's form too (`…_VID&0002054C_PID&0CE6…`, EDGE_CASES D27).
fn names_ids(path: &str, vid: u16, pid: u16, interface: Option<u8>) -> bool {
    let Some(ids) = parse_hardware_id(path) else {
        return false;
    };
    ids.vid == vid
        && ids.pid == pid
        && match (interface, ids.interface) {
            (Some(mi), Some(theirs)) => mi == theirs,
            _ => true,
        }
}

/// This process's exe as Windows' device path (`\Device\HarddiskVolume3\x\y.exe`), the form HidHide keeps its
/// whitelist in: links and substituted drives resolved, as the system loaded the image.
fn own_image_path() -> Option<String> {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_NAME_NATIVE, QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY: our own process's pseudo handle (never closed); a buffer of the length given.
    unsafe {
        QueryFullProcessImageNameW(
            GetCurrentProcess(),
            PROCESS_NAME_NATIVE,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    }
    .ok()?;
    (len > 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
}

/// HidHide's "get" requests: `CTL_CODE(0x8001, f, METHOD_BUFFERED, FILE_READ_DATA)`.
const fn get(function: u32) -> u32 {
    (0x8001 << 16) | (0x0001 << 14) | (function << 2)
}
const GET_WHITELIST: u32 = get(2048);
const GET_BLACKLIST: u32 = get(2050);
const GET_ACTIVE: u32 = get(2052);

/// Reads HidHide's settings. `None`: not readable (not installed, not running, another version refusing): the
/// doctor never depends on it.
pub fn config() -> Option<Config> {
    read().ok()
}

/// [`config`], with why it failed: `Err` the Windows error of the open (HidHide's driver takes one reader at a time:
/// its own window open refuses ours), 0 when the open worked but a request didn't.
pub fn read() -> Result<Config, u32> {
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    // SAFETY: a constant path; the handle is closed below.
    let handle = unsafe {
        CreateFileW(
            w!(r"\\.\HidHide"),
            GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
    }
    .map_err(|e| e.code().0 as u32)?;
    let read = || {
        let mut active = [0u8; 1];
        // "active" takes exactly one byte (four are refused, error 87).
        // Fewer bytes back: not read, rather than "off".
        if ioctl(handle, GET_ACTIVE, Some(&mut active))? != 1 {
            return None;
        }
        Some(Config {
            active: active[0] != 0,
            whitelist: list(handle, GET_WHITELIST)?,
            blacklist: list(handle, GET_BLACKLIST)?,
        })
    };
    let config = read();
    // SAFETY: the handle opened above.
    unsafe {
        let _ = CloseHandle(handle);
    }
    config.ok_or(0)
}

/// A list request: asked once with no buffer for its size, then with exactly that size. The list can grow in
/// between (the user editing it in HidHide's window): asked again then, a few times, so the doctor doesn't flip to
/// "unreadable" and back.
fn list(handle: windows::Win32::Foundation::HANDLE, code: u32) -> Option<Vec<String>> {
    for _ in 0..3 {
        let size = ioctl(handle, code, None)?;
        if size == 0 {
            return Some(Vec::new());
        }
        let mut buffer = vec![0u8; size];
        if let Some(got) = ioctl(handle, code, Some(&mut buffer)) {
            return Some(multi_string(&buffer[..got.min(size)]));
        }
    }
    None
}

/// One request; the bytes returned.
fn ioctl(
    handle: windows::Win32::Foundation::HANDLE,
    code: u32,
    out: Option<&mut [u8]>,
) -> Option<usize> {
    use windows::Win32::System::IO::DeviceIoControl;
    let mut returned = 0u32;
    let (ptr, len) = match out {
        Some(b) => (b.as_mut_ptr().cast(), b.len() as u32),
        None => (std::ptr::null_mut(), 0),
    };
    // SAFETY: the buffer, when given, is valid for `len` bytes; no input buffer.
    unsafe {
        DeviceIoControl(
            handle,
            code,
            None,
            0,
            Some(ptr),
            len,
            Some(&mut returned),
            None,
        )
    }
    .ok()?;
    Some(returned as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blacklisted_path_names_the_ids_and_its_interface() {
        let hid = r"HID\VID_3344&PID_43F4&MI_00\8&6A7B8C9&0&0000";
        assert!(names_ids(hid, 0x3344, 0x43F4, Some(0)));
        assert!(names_ids(hid, 0x3344, 0x43F4, None));
        assert!(!names_ids(hid, 0x3344, 0x43F4, Some(1)));
        assert!(!names_ids(hid, 0x3344, 0x40D7, None));
        // The USB parent: no interface in the path, so any interface of it.
        assert!(names_ids(
            r"USB\VID_3344&PID_43F4\FF12",
            0x3344,
            0x43F4,
            Some(2)
        ));
    }

    #[test]
    fn an_entry_naming_no_ids_makes_the_reading_unsure() {
        let config = |blacklist: &[&str]| Config {
            active: true,
            whitelist: vec![],
            blacklist: blacklist.iter().map(|s| s.to_string()).collect(),
        };
        assert!(!config(&[r"HID\VID_3344&PID_43F4&MI_00\8&6A7B8C9&0&0000"]).has_unread_entries());
        assert!(config(&[r"HID\SOMETHING_ELSE\1"]).has_unread_entries());
    }

    #[test]
    fn a_bluetooth_path_names_its_ids_too() {
        // D27: a DualSense over Bluetooth, hidden, read "not hidden" before.
        let classic =
            r"HID\{00001124-0000-1000-8000-00805f9b34fb}_VID&0002054c_PID&0ce6&Col01\9&1A2B&0&0000";
        assert!(names_ids(classic, 0x054C, 0x0CE6, None));
        assert!(!names_ids(classic, 0x054C, 0x0DF2, None));
        let low_energy = r"HID\{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02045e_PID&0b13_REV&0509_c8a1\a&1&0000";
        assert!(names_ids(low_energy, 0x045E, 0x0B13, None));
        assert!(!names_ids(r"HID\SOMETHING_ELSE\1", 0x045E, 0x0B13, None));
    }

    #[test]
    fn the_request_codes_are_hidhides() {
        // CTL_CODE(0x8001, 2052, METHOD_BUFFERED, FILE_READ_DATA)
        assert_eq!(GET_ACTIVE, 0x8001_6010);
        assert_eq!(GET_WHITELIST, 0x8001_6000);
        assert_eq!(GET_BLACKLIST, 0x8001_6008);
    }
}
