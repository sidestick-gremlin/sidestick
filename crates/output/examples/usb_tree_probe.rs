//! A dev probe: where each LED brand's HID interface sits in Windows' device tree (DESIGN.md "LED control",
//! "Paired without asking first"). Not part of the app. Read only.
//!
//! ```text
//! cargo run -p sidestick-output --example usb_tree_probe
//! ```
//!
//! For every HID interface of a Virpil (vendor 3344) or Sony (054C) device: its path, then its device node's
//! instance ID and each parent's, up to the root. Only those vendors' nodes are walked: never vJoy's.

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
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_IDW, CM_Get_Parent, CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
        SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW,
    };
    use windows::Win32::Devices::HumanInterfaceDevice::HidD_GetHidGuid;
    use windows::core::PCWSTR;

    const VENDORS: [&str; 2] = ["vid_3344", "vid_054c"];

    pub fn main() {
        unsafe {
            let guid = HidD_GetHidGuid();
            let Ok(set) = SetupDiGetClassDevsW(
                Some(&guid),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            ) else {
                println!("No HID listing.");
                return;
            };
            let mut data = SP_DEVICE_INTERFACE_DATA {
                cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };
            let mut walking = std::time::Duration::ZERO;
            let mut index = 0;
            while SetupDiEnumDeviceInterfaces(set, None, &guid, index, &mut data).is_ok() {
                index += 1;
                let mut buffer = [0u64; 256];
                let detail = buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                let mut node = SP_DEVINFO_DATA {
                    cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                    ..Default::default()
                };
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
                let path = wide(std::slice::from_raw_parts(start, max));
                let lower = path.to_ascii_lowercase();
                if !VENDORS.iter().any(|v| lower.contains(v)) {
                    continue;
                }
                println!("{path}");
                let t = std::time::Instant::now();
                let mut inst = node.DevInst;
                for depth in 0..8 {
                    let mut id = [0u16; 512];
                    if CM_Get_Device_IDW(inst, &mut id, 0) != CR_SUCCESS {
                        break;
                    }
                    println!("  {:>width$}{}", "", wide(&id), width = depth * 2);
                    let mut parent = 0u32;
                    if CM_Get_Parent(&mut parent, inst, 0) != CR_SUCCESS {
                        break;
                    }
                    inst = parent;
                }
                walking += t.elapsed();
                println!();
            }
            println!("Walking the trees (printing included): {walking:?}");
            let _ = SetupDiDestroyDeviceInfoList(set);
        }
    }

    fn wide(w: &[u16]) -> String {
        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    }
}
