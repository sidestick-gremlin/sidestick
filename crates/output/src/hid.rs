//! The HID interfaces Windows lists, for the LED brands ([`crate::brand`]): their paths, USB IDs, strings and
//! feature reports. Read only: an interface is opened with no access rights to say what it is, which never
//! disturbs anyone using it. Writing is each brand's own.

use std::ffi::c_void;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
    SetupDiGetDeviceInterfaceDetailW,
};
use windows::Win32::Devices::HumanInterfaceDevice::{
    HID_COLLECTION_INFORMATION, HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_REPORT_TYPE, HIDP_VALUE_CAPS,
    HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString,
    HidD_GetSerialNumberString, HidP_Feature, HidP_GetButtonCaps, HidP_GetCaps, HidP_GetValueCaps,
    HidP_Input, HidP_Output, PHIDP_PREPARSED_DATA,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::PCWSTR;

use crate::brand::{FeatureReports, LedInterface};
use crate::share::{InterfaceFacts, LedSupport, ReportKind, ShareDevice, ShareInterface};

/// Every HID interface plugged in whose vendor ID `keep` takes, LED ones or not.
pub(crate) fn interfaces(keep: impl Fn(u16) -> bool) -> Vec<LedInterface> {
    let mut out = Vec::new();
    for (path, node) in hid_paths() {
        let Some((vid, pid)) = usb_ids(&path) else {
            continue;
        };
        if !keep(vid) {
            continue;
        }
        let Some(handle) = open(&path, 0) else {
            continue;
        };
        let Caps {
            usage_page,
            usage,
            output_len,
            feature_len,
            feature_reports,
            sent_pages,
        } = caps(handle).unwrap_or_default();
        let product =
            string(handle, |h, b, n| unsafe { HidD_GetProductString(h, b, n) }).unwrap_or_default();
        let serial = string(handle, |h, b, n| unsafe {
            HidD_GetSerialNumberString(h, b, n)
        });
        unsafe {
            let _ = CloseHandle(handle);
        }
        out.push(LedInterface {
            path,
            vid,
            pid,
            product,
            serial,
            usage_page,
            usage,
            output_len,
            feature_len,
            feature_reports,
            sent_pages,
            parent: usb_parent(node),
        });
    }
    out
}

/// The paths of every HID interface present, each with its device node (its HID collection's).
fn hid_paths() -> Vec<(String, u32)> {
    let mut out = Vec::new();
    unsafe {
        let guid = HidD_GetHidGuid();
        let Ok(set) = SetupDiGetClassDevsW(
            Some(&guid),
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
        while SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut data).is_ok() {
            index += 1;
            // The detail is a size field then the path: room for a long path, 8-byte aligned.
            let mut buffer = [0u64; 256];
            let mut node = SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            };
            let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(
                set,
                &data,
                Some(detail),
                size_of_val(&buffer) as u32,
                None,
                Some(&mut node),
            )
            .is_err()
            {
                continue;
            }
            let start = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
            let max = (size_of_val(&buffer) - 4) / 2;
            let wide = std::slice::from_raw_parts(start, max);
            out.push((wide_string(wide), node.DevInst));
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}

/// The USB device a HID interface's node belongs to: its first parent that's neither a HID collection (`HID\…`) nor
/// one interface of a composite device (`…&MI_xx`), e.g. `USB\VID_3344&PID_40D7\01234500` (a serial) or
/// `USB\VID_054C&PID_0CE6\8&4A5B6C7D&0&8` (the port). Over Bluetooth, the Bluetooth device's node. A few levels at
/// most, from the brands' own nodes only: never anyone else's (vJoy's).
fn usb_parent(node: u32) -> Option<String> {
    let mut at = node;
    for _ in 0..4 {
        let mut parent = 0u32;
        if unsafe { CM_Get_Parent(&mut parent, at, 0) } != CR_SUCCESS {
            return None;
        }
        let mut id = [0u16; 256];
        if unsafe { CM_Get_Device_IDW(parent, &mut id, 0) } != CR_SUCCESS {
            return None;
        }
        let id = wide_string(&id);
        if !is_part(&id) {
            return Some(id);
        }
        at = parent;
    }
    None
}

/// A HID collection or one interface of a composite USB device: a part of a device, not the device.
fn is_part(instance: &str) -> bool {
    let upper = instance.to_ascii_uppercase();
    upper.starts_with(r"HID\") || upper.contains("&MI_")
}

/// `\\?\hid#vid_3344&pid_40d7&mi_01#…` → (0x3344, 0x40D7).
fn usb_ids(path: &str) -> Option<(u16, u16)> {
    let lower = path.to_ascii_lowercase();
    let hex = |key: &str| -> Option<u16> {
        let at = lower.find(key)? + key.len();
        u16::from_str_radix(lower.get(at..at + 4)?, 16).ok()
    };
    Some((hex("vid_")?, hex("pid_")?))
}

/// Opens an interface, shared with everyone else using it. `access` 0: only to read what it is.
pub(crate) fn open(path: &str, access: u32) -> Option<HANDLE> {
    let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
    unsafe {
        CreateFileW(
            PCWSTR(path.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()
    }
}

/// What an interface says it is.
#[derive(Default)]
struct Caps {
    usage_page: u16,
    usage: u16,
    output_len: u16,
    feature_len: u16,
    /// Each feature report (ID, length with the ID).
    feature_reports: FeatureReports,
    /// The usage page of every output and feature field: [`sent_pages`].
    sent_pages: Vec<u16>,
}

fn caps(handle: HANDLE) -> Option<Caps> {
    unsafe {
        let mut preparsed = PHIDP_PREPARSED_DATA::default();
        if !HidD_GetPreparsedData(handle, &mut preparsed) {
            return None;
        }
        let mut caps = HIDP_CAPS::default();
        let ok = HidP_GetCaps(preparsed, &mut caps).is_ok();
        let (reports, pages) = match ok {
            true => (
                lengths(
                    preparsed,
                    HidP_Feature,
                    caps.NumberFeatureValueCaps,
                    caps.NumberFeatureButtonCaps,
                ),
                sent_pages(preparsed, &caps),
            ),
            false => (Vec::new(), Vec::new()),
        };
        let _ = HidD_FreePreparsedData(preparsed);
        ok.then_some(Caps {
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            output_len: caps.OutputReportByteLength,
            feature_len: caps.FeatureReportByteLength,
            feature_reports: reports,
            sent_pages: pages,
        })
    }
}

/// Each report ID of this kind and its length (the ID's byte included), counted from the values and buttons the
/// descriptor puts in it. Safety: `preparsed` is valid.
unsafe fn lengths(
    preparsed: PHIDP_PREPARSED_DATA,
    kind: HIDP_REPORT_TYPE,
    value_caps: u16,
    button_caps: u16,
) -> Vec<(u8, u16)> {
    let mut bits: Vec<(u8, u32)> = Vec::new();
    let mut add = |id: u8, n: u32| match bits.iter_mut().find(|(i, _)| *i == id) {
        Some((_, b)) => *b += n,
        None => bits.push((id, n)),
    };
    unsafe {
        let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(value_caps)];
        let mut len = value_caps;
        if HidP_GetValueCaps(kind, values.as_mut_ptr(), &mut len, preparsed).is_ok() {
            for v in &values[..usize::from(len)] {
                add(v.ReportID, u32::from(v.BitSize) * u32::from(v.ReportCount));
            }
        }
        let mut buttons = vec![HIDP_BUTTON_CAPS::default(); usize::from(button_caps)];
        let mut len = button_caps;
        if HidP_GetButtonCaps(kind, buttons.as_mut_ptr(), &mut len, preparsed).is_ok() {
            for b in &buttons[..usize::from(len)] {
                let n = if b.IsRange {
                    u32::from(b.Anonymous.Range.UsageMax - b.Anonymous.Range.UsageMin) + 1
                } else {
                    1
                };
                add(b.ReportID, n);
            }
        }
    }
    let mut reports: Vec<(u8, u16)> = bits
        .into_iter()
        .map(|(id, b)| (id, (b.div_ceil(8) + 1) as u16))
        .collect();
    reports.sort();
    reports
}

/// The usage page of every output and feature field, each once, sorted: what can be sent to the interface, by
/// page, for the unknown LED device's sort ([`crate::share::led_support`], EDGE_CASES G24). Safety: `preparsed` is
/// valid and `caps` is its own.
unsafe fn sent_pages(preparsed: PHIDP_PREPARSED_DATA, caps: &HIDP_CAPS) -> Vec<u16> {
    let mut pages = Vec::new();
    for (kind, value_caps, button_caps) in [
        (
            HidP_Output,
            caps.NumberOutputValueCaps,
            caps.NumberOutputButtonCaps,
        ),
        (
            HidP_Feature,
            caps.NumberFeatureValueCaps,
            caps.NumberFeatureButtonCaps,
        ),
    ] {
        unsafe {
            let mut values = vec![HIDP_VALUE_CAPS::default(); usize::from(value_caps)];
            let mut len = value_caps;
            if value_caps > 0
                && HidP_GetValueCaps(kind, values.as_mut_ptr(), &mut len, preparsed).is_ok()
            {
                pages.extend(values[..usize::from(len)].iter().map(|v| v.UsagePage));
            }
            let mut buttons = vec![HIDP_BUTTON_CAPS::default(); usize::from(button_caps)];
            let mut len = button_caps;
            if button_caps > 0
                && HidP_GetButtonCaps(kind, buttons.as_mut_ptr(), &mut len, preparsed).is_ok()
            {
                pages.extend(buttons[..usize::from(len)].iter().map(|b| b.UsagePage));
            }
        }
    }
    pages.sort_unstable();
    pages.dedup();
    pages
}

/// `IOCTL_HID_GET_COLLECTION_INFORMATION` (hidclass.h): the USB IDs, the release number and the size of Windows'
/// description. Any access: it works on a handle opened only to read what the interface is.
const IOCTL_HID_GET_COLLECTION_INFORMATION: u32 = 0x000B_01A8;
/// `IOCTL_HID_GET_COLLECTION_DESCRIPTOR` (hidclass.h): Windows' description itself, what `HidD_GetPreparsedData`
/// reads (the share sends it as it is: [`crate::share`]).
const IOCTL_HID_GET_COLLECTION_DESCRIPTOR: u32 = 0x000B_0193;

/// What one model's interfaces say, for the unknown LED device's share (DESIGN.md "LED control", unknown devices):
/// every interface of that USB vendor and product ID plugged in, one of each (twins say the same).
pub(crate) fn share_device(vid: u16, pid: u16) -> Option<ShareDevice> {
    let paths: Vec<String> = (hid_paths().into_iter())
        .map(|(p, _)| p)
        .filter(|p| usb_ids(p) == Some((vid, pid)))
        .collect();
    let mut device = ShareDevice {
        product: String::new(),
        vid,
        pid,
        version: 0,
        support: None,
        interfaces: Vec::new(),
    };
    let mut facts = Vec::new();
    for path in &paths {
        let Some(handle) = open(path, 0) else {
            continue;
        };
        if device.product.is_empty() {
            device.product = string(handle, |h, b, n| unsafe { HidD_GetProductString(h, b, n) })
                .unwrap_or_default();
        }
        let info = collection_info(handle);
        if let Some(info) = info {
            device.version = info.VersionNumber;
        }
        let preparsed = info.and_then(|i| collection_descriptor(handle, i.DescriptorSize));
        let mut one = ShareInterface {
            mi: interface_number(path),
            ..Default::default()
        };
        unsafe {
            let mut parsed = PHIDP_PREPARSED_DATA::default();
            if HidD_GetPreparsedData(handle, &mut parsed) {
                let mut caps = HIDP_CAPS::default();
                if HidP_GetCaps(parsed, &mut caps).is_ok() {
                    one.usage_page = caps.UsagePage;
                    one.usage = caps.Usage;
                    one.longest = [
                        caps.InputReportByteLength,
                        caps.OutputReportByteLength,
                        caps.FeatureReportByteLength,
                    ];
                    one.sent_pages = sent_pages(parsed, &caps);
                    for (kind, report, values, buttons) in [
                        (
                            ReportKind::Input,
                            HidP_Input,
                            caps.NumberInputValueCaps,
                            caps.NumberInputButtonCaps,
                        ),
                        (
                            ReportKind::Output,
                            HidP_Output,
                            caps.NumberOutputValueCaps,
                            caps.NumberOutputButtonCaps,
                        ),
                        (
                            ReportKind::Feature,
                            HidP_Feature,
                            caps.NumberFeatureValueCaps,
                            caps.NumberFeatureButtonCaps,
                        ),
                    ] {
                        for (id, _) in lengths(parsed, report, values, buttons) {
                            one.reports.push((kind, id));
                        }
                    }
                }
                let _ = HidD_FreePreparsedData(parsed);
            }
            let _ = CloseHandle(handle);
        }
        one.preparsed = preparsed.unwrap_or_default();
        facts.push(InterfaceFacts {
            usage_page: one.usage_page,
            sent_pages: one.sent_pages.clone(),
        });
        device.interfaces.push(one);
    }
    // Twins say the same: one of each interface.
    device
        .interfaces
        .sort_by_key(|i| (i.mi, i.usage_page, i.usage));
    device
        .interfaces
        .dedup_by_key(|i| (i.mi, i.usage_page, i.usage));
    device.support = crate::share::led_support(crate::brand::LedBrand::of(vid).is_some(), &facts);
    (!device.interfaces.is_empty()).then_some(device)
}

/// Every model plugged in among `models`, sorted by what its interfaces could do with LEDs, with its product name.
pub(crate) fn led_models(models: &[(u16, u16)]) -> Vec<((u16, u16), String, Option<LedSupport>)> {
    let mut found: Vec<((u16, u16), String, Vec<InterfaceFacts>)> = Vec::new();
    for i in interfaces(|vid| models.iter().any(|(v, _)| *v == vid)) {
        if !models.contains(&(i.vid, i.pid)) {
            continue;
        }
        let facts = InterfaceFacts {
            usage_page: i.usage_page,
            sent_pages: i.sent_pages,
        };
        match found.iter_mut().find(|(m, _, _)| *m == (i.vid, i.pid)) {
            Some((_, name, all)) => {
                if name.is_empty() {
                    *name = i.product;
                }
                all.push(facts);
            }
            None => found.push(((i.vid, i.pid), i.product, vec![facts])),
        }
    }
    (found.into_iter())
        .map(|((vid, pid), name, facts)| {
            let brand = crate::brand::LedBrand::of(vid).is_some();
            ((vid, pid), name, crate::share::led_support(brand, &facts))
        })
        .collect()
}

fn collection_info(handle: HANDLE) -> Option<HID_COLLECTION_INFORMATION> {
    let mut info = HID_COLLECTION_INFORMATION::default();
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_HID_GET_COLLECTION_INFORMATION,
            None,
            0,
            Some(&mut info as *mut _ as *mut c_void),
            size_of::<HID_COLLECTION_INFORMATION>() as u32,
            Some(&mut got),
            None,
        )
        .ok()?;
    }
    Some(info)
}

fn collection_descriptor(handle: HANDLE, size: u32) -> Option<Vec<u8>> {
    // A description is a few kilobytes: anything past 1 MB is a driver's mistake, not read.
    if size == 0 || size > 1 << 20 {
        return None;
    }
    let mut out = vec![0u8; size as usize];
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            handle,
            IOCTL_HID_GET_COLLECTION_DESCRIPTOR,
            None,
            0,
            Some(out.as_mut_ptr() as *mut c_void),
            size,
            Some(&mut got),
            None,
        )
        .ok()?;
    }
    out.truncate(got as usize);
    Some(out)
}

/// `…&mi_01#…` → 1.
fn interface_number(path: &str) -> Option<u8> {
    let lower = path.to_ascii_lowercase();
    let at = lower.find("&mi_")? + 4;
    u8::from_str_radix(lower.get(at..at + 2)?, 16).ok()
}

/// One of the device's strings (product, serial).
fn string(handle: HANDLE, get: impl Fn(HANDLE, *mut c_void, u32) -> bool) -> Option<String> {
    let mut buffer = [0u16; 127];
    let ok = get(
        handle,
        buffer.as_mut_ptr() as *mut c_void,
        size_of_val(&buffer) as u32,
    );
    let s = wide_string(&buffer);
    (ok && !s.trim().is_empty()).then(|| s.trim().to_string())
}

fn wide_string(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_from_the_path() {
        assert_eq!(
            usb_ids(
                r"\\?\hid#vid_3344&pid_40d7&mi_01#9&1a2b3c4d&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
            ),
            Some((0x3344, 0x40D7))
        );
        assert_eq!(usb_ids(r"\\?\hid#something"), None);
    }

    /// Each interface's preparsed data in a share's text, in an aligned buffer (Windows reads it as a structure).
    fn preparsed_in(share: &str) -> Vec<Vec<u64>> {
        let mut out = Vec::new();
        let mut lines = share.lines();
        while let Some(line) = lines.next() {
            if !line.starts_with("Windows' description") {
                continue;
            }
            let bytes: Vec<u8> = (lines.by_ref())
                .take_while(|l| !l.trim().is_empty())
                .flat_map(|l| l.split_whitespace())
                .map(|b| u8::from_str_radix(b, 16).unwrap())
                .collect();
            let mut aligned = vec![0u64; bytes.len().div_ceil(8)];
            // SAFETY: `aligned` holds at least `bytes.len()` bytes.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    bytes.as_ptr(),
                    aligned.as_mut_ptr() as *mut u8,
                    bytes.len(),
                );
            }
            out.push(aligned);
        }
        out
    }

    fn pages_of(preparsed: &mut [u64]) -> Vec<u16> {
        let parsed = PHIDP_PREPARSED_DATA(preparsed.as_mut_ptr() as isize);
        let mut caps = HIDP_CAPS::default();
        // SAFETY: the share's bytes are Windows' own description, as `HidD_GetPreparsedData` gives it.
        unsafe {
            assert!(HidP_GetCaps(parsed, &mut caps).is_ok(), "Windows reads it");
            sent_pages(parsed, &caps)
        }
    }

    #[test]
    fn the_fathers_shares_send_on_vendor_pages() {
        // EDGE_CASES G24: the outputs sit inside the game controller's collection (page 1), on a vendor page.
        let velocity = include_str!("../tests/data/turtle-beach-velocityone-flight-10F5-7001.txt");
        let mut found = preparsed_in(velocity);
        assert_eq!(found.len(), 2);
        assert_eq!(pages_of(&mut found[0]), vec![0xFF00], "the yoke, MI_00");
        assert_eq!(pages_of(&mut found[1]), Vec::<u16>::new(), "the quadrant");
        let pap3 = include_str!("../tests/data/winwing-pap-3-4098-BF0F.txt");
        let mut found = preparsed_in(pap3);
        assert_eq!(found.len(), 1);
        assert_eq!(pages_of(&mut found[0]), vec![0x00FF]);
    }

    #[test]
    fn a_device_is_the_first_node_that_isnt_a_part() {
        // A WarBRD and a DualSense: collection, composite interface, then the device.
        assert!(is_part(r"HID\VID_3344&PID_40D7&MI_01\9&1A2B3C4D&0&0000"));
        assert!(is_part(r"USB\VID_3344&PID_40D7&MI_01\8&2A3B4C5D&0&0001"));
        assert!(!is_part(r"USB\VID_3344&PID_40D7\01234500"));
        assert!(!is_part(r"USB\VID_054C&PID_0CE6\8&4A5B6C7D&0&8"));
        assert!(!is_part(
            r"BTHENUM\{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0CE6\8&1&0"
        ));
    }
}
