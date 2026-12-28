//! A dev probe: can we light a Sony DualSense's lightbar? Not part of the app.
//!
//! ```text
//! cargo run -p sidestick-output --example dualsense_probe -- list
//! cargo run -p sidestick-output --example dualsense_probe -- color 255 0 0
//! cargo run -p sidestick-output --example dualsense_probe -- players 5
//! ```
//!
//! `list` only reads: every HID interface of a Sony device (vendor 054C), with its report sizes. `color` sets the
//! lightbar, `players` the five small white LEDs under the touchpad (a bit mask, 0 to 31). The layout is the public one
//! of Linux's `hid-playstation` driver: an output report, USB ID 0x02 (48 bytes on Windows), Bluetooth ID 0x31 (78 bytes, a
//! CRC-32 at its end). Never touches vJoy, HidHide or the Virpils. The controller keeps the color until it's switched
//! off or another program (Steam) sets it.

#[cfg(windows)]
fn main() {
    probe::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}

#[cfg(windows)]
mod probe {
    use std::ffi::c_void;

    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::{
        HIDP_CAPS, HidD_FreePreparsedData, HidD_GetHidGuid, HidD_GetPreparsedData,
        HidD_GetProductString, HidP_GetCaps, PHIDP_PREPARSED_DATA,
    };
    use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;

    struct Interface {
        path: String,
        bluetooth: bool,
        product: String,
        usage: (u16, u16),
        input: u16,
        output: u16,
        feature: u16,
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let found = sony();
        match args.first().map(String::as_str) {
            Some("list") | None => {
                if found.is_empty() {
                    println!(
                        "No Sony HID interface seen (unplugged, or hidden by HidHide from this exe)."
                    );
                }
                for i in &found {
                    println!(
                        "{} ({}): usage {:04X}:{:04X}, input {} B, output {} B, feature {} B\n   {}",
                        i.product,
                        if i.bluetooth { "Bluetooth" } else { "USB" },
                        i.usage.0,
                        i.usage.1,
                        i.input,
                        i.output,
                        i.feature,
                        i.path
                    );
                }
            }
            Some("color") => {
                let c: Vec<u8> = args[1..].iter().filter_map(|a| a.parse().ok()).collect();
                let [r, g, b] = c[..] else {
                    eprintln!("color <red> <green> <blue>, each 0 to 255");
                    return;
                };
                send(&found, Change::Lightbar(r, g, b));
            }
            Some("players") => {
                let Some(mask) = args.get(1).and_then(|a| a.parse::<u8>().ok()) else {
                    eprintln!("players <mask 0 to 31>");
                    return;
                };
                send(&found, Change::Players(mask & 0x1F));
            }
            Some(other) => eprintln!("unknown: {other} (list, color, players)"),
        }
    }

    enum Change {
        Lightbar(u8, u8, u8),
        Players(u8),
    }

    /// The common part of the output report (47 bytes, hid-playstation's `dualsense_output_report_common`).
    fn common(change: &Change) -> [u8; 47] {
        let mut c = [0u8; 47];
        match *change {
            Change::Lightbar(r, g, b) => {
                c[1] = 0x04; // valid_flag1: lightbar control
                c[38] = 0x02; // valid_flag2: lightbar setup control
                c[41] = 0x02; // lightbar_setup: light on (the start-up fade out of the way)
                c[44] = r;
                c[45] = g;
                c[46] = b;
            }
            Change::Players(mask) => {
                c[1] = 0x10; // valid_flag1: player indicator control
                c[43] = mask;
            }
        }
        c
    }

    fn send(found: &[Interface], change: Change) {
        // The gamepad's own interface: usage page 1 (generic desktop), usage 5 (game pad).
        let Some(i) = found.iter().find(|i| i.usage == (0x01, 0x05)) else {
            eprintln!("No DualSense game pad interface seen: `list` says what is there.");
            return;
        };
        let common = common(&change);
        let report: Vec<u8> = if i.bluetooth {
            let mut r = vec![0u8; 78];
            r[0] = 0x31;
            r[1] = 0x00; // sequence tag (upper nibble)
            r[2] = 0x10; // tag
            r[3..50].copy_from_slice(&common);
            // CRC-32 over a seed byte 0xA2 (a HID output report on Bluetooth) and the report, little-endian at the end.
            let mut seeded = vec![0xA2];
            seeded.extend_from_slice(&r[..74]);
            r[74..78].copy_from_slice(&crc32(&seeded).to_le_bytes());
            r
        } else {
            // On Windows the USB interface says 48 bytes: the ID and the common part, nothing after.
            let mut r = vec![0u8; 48];
            r[0] = 0x02;
            r[1..48].copy_from_slice(&common);
            r
        };
        // Windows wants exactly the interface's output length.
        let mut buffer = report.clone();
        buffer.resize(usize::from(i.output), 0);
        let Some(handle) = open(&i.path, (GENERIC_READ | GENERIC_WRITE).0) else {
            eprintln!(
                "Can't open it for writing: {}",
                windows::core::Error::from_thread().message()
            );
            return;
        };
        // Written to the interrupt pipe (WriteFile): `HidD_SetOutputReport`'s control pipe is refused by the DualSense
        // ("A device attached to the system is not functioning", tried 2026-11-20).
        let mut written = 0u32;
        let ok = unsafe {
            WriteFile(
                handle.0,
                buffer.as_ptr(),
                buffer.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        } != 0;
        let error = windows::core::Error::from_thread();
        unsafe {
            let _ = CloseHandle(handle);
        }
        if ok {
            println!(
                "Sent {} bytes ({}). Look at the controller.",
                buffer.len(),
                if i.bluetooth { "Bluetooth" } else { "USB" }
            );
        } else {
            eprintln!("Refused: {}", error.message());
        }
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WriteFile(
            file: *mut c_void,
            buffer: *const u8,
            len: u32,
            written: *mut u32,
            overlapped: *mut c_void,
        ) -> i32;
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn sony() -> Vec<Interface> {
        let mut out = Vec::new();
        for path in hid_paths() {
            let lower = path.to_ascii_lowercase();
            let usb = lower.contains("vid_054c");
            let bluetooth = lower.contains("vid&0002054c") || lower.contains("vid&0001054c");
            if !usb && !bluetooth {
                continue;
            }
            let Some(handle) = open(&path, 0) else {
                continue;
            };
            let mut name = [0u16; 127];
            let read = unsafe {
                HidD_GetProductString(
                    handle,
                    name.as_mut_ptr() as *mut c_void,
                    size_of_val(&name) as u32,
                )
            };
            let product = if read { wide(&name) } else { String::new() };
            let caps = caps(handle).unwrap_or_default();
            unsafe {
                let _ = CloseHandle(handle);
            }
            out.push(Interface {
                path,
                bluetooth,
                product,
                usage: (caps.UsagePage, caps.Usage),
                input: caps.InputReportByteLength,
                output: caps.OutputReportByteLength,
                feature: caps.FeatureReportByteLength,
            });
        }
        out
    }

    fn caps(handle: HANDLE) -> Option<HIDP_CAPS> {
        unsafe {
            let mut preparsed = PHIDP_PREPARSED_DATA::default();
            if !HidD_GetPreparsedData(handle, &mut preparsed) {
                return None;
            }
            let mut caps = HIDP_CAPS::default();
            let ok = HidP_GetCaps(preparsed, &mut caps).is_ok();
            let _ = HidD_FreePreparsedData(preparsed);
            ok.then_some(caps)
        }
    }

    fn hid_paths() -> Vec<String> {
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
                let mut buffer = [0u64; 256];
                let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &data,
                    Some(detail),
                    size_of_val(&buffer) as u32,
                    None,
                    None,
                )
                .is_err()
                {
                    continue;
                }
                let start = std::ptr::addr_of!((*detail).DevicePath) as *const u16;
                let max = (size_of_val(&buffer) - 4) / 2;
                out.push(wide(std::slice::from_raw_parts(start, max)));
            }
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
        out
    }

    fn wide(w: &[u16]) -> String {
        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    }

    fn open(path: &str, access: u32) -> Option<HANDLE> {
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
}
