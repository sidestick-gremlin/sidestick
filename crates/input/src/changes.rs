//! Windows telling us that a game device arrived or left (listing the devices every second
//! was a third of the app's CPU). Only a trigger: the caller still lists the devices itself, and keeps a slow
//! listing as a safety net, since Windows' word alone isn't trusted (a device unhidden by HidHide, D5, sends
//! nothing).

use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0,
    CM_NOTIFY_FILTER_0_0, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CM_Register_Notification,
    CM_Unregister_Notification, CR_SUCCESS, HCMNOTIFICATION,
};
use windows::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows::core::GUID;

use crate::loupedeck::SERIAL_PORTS;

/// Counts the HID devices arriving and leaving (game devices are HID) and the serial ports (a Loupedeck is one), until
/// dropped.
#[derive(Debug)]
pub struct DeviceChanges {
    count: Arc<AtomicU64>,
    /// The HID devices', then the serial ports' when Windows took it too (else the safety listing finds those).
    handles: Vec<HCMNOTIFICATION>,
}

// The handles are only used to unregister, from whichever thread drops it.
unsafe impl Send for DeviceChanges {}

impl DeviceChanges {
    /// None when Windows won't register us: the caller lists the devices often, as before.
    pub fn watch() -> Option<Self> {
        let count = Arc::new(AtomicU64::new(0));
        let mut handles = vec![register(&count, GUID_DEVINTERFACE_HID)?];
        handles.extend(register(&count, SERIAL_PORTS));
        Some(Self { count, handles })
    }

    /// How many arrivals and removals so far: a new number means something changed.
    pub fn count(&self) -> u64 {
        self.count.load(Ordering::Relaxed)
    }
}

fn register(count: &Arc<AtomicU64>, class: GUID) -> Option<HCMNOTIFICATION> {
    let filter = CM_NOTIFY_FILTER {
        cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        u: CM_NOTIFY_FILTER_0 {
            DeviceInterface: CM_NOTIFY_FILTER_0_0 { ClassGuid: class },
        },
        ..Default::default()
    };
    let mut handle = HCMNOTIFICATION::default();
    // The callback gets the counter: it lives as long as the `DeviceChanges`, which unregisters (and so waits for any
    // callback running) before letting it go.
    let result = unsafe {
        CM_Register_Notification(
            &filter,
            Some(Arc::as_ptr(count).cast()),
            Some(on_change),
            &mut handle,
        )
    };
    (result == CR_SUCCESS).then_some(handle)
}

impl Drop for DeviceChanges {
    fn drop(&mut self) {
        for &handle in &self.handles {
            // SAFETY: registered by `watch`, unregistered once.
            let _ = unsafe { CM_Unregister_Notification(handle) };
        }
    }
}

/// On a Windows thread pool thread: nothing that can panic.
unsafe extern "system" fn on_change(
    _: HCMNOTIFICATION,
    context: *const c_void,
    _: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    let count = unsafe { &*context.cast::<AtomicU64>() };
    count.fetch_add(1, Ordering::Relaxed);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_registers_us() {
        // Plugging a device in can't be done in a test: this checks the registration and the clean drop.
        let changes = DeviceChanges::watch().expect("registered");
        assert_eq!(changes.count(), 0);
    }
}
