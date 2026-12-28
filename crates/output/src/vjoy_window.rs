//! `vJoyInterface.dll`'s hidden window, kept from letting go of vJoy for somebody else's device (EDGE_CASES V7).
//!
//! The DLL listens there for vJoy's own devices leaving, and then lets go of every one it holds. It never looks at which
//! device left, and Windows tells **every** top-level window when a serial port or a drive leaves: a Loupedeck
//! unplugged put every vJoy device at neutral for half a second. So we stand in front of its
//! window procedure and let through only the messages it asked for: vJoy's interfaces and the handles it opened.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DBT_DEVTYP_DEVICEINTERFACE, DBT_DEVTYP_HANDLE, DEV_BROADCAST_HDR,
    DEV_BROADCAST_HDR_DEVICE_TYPE, DefWindowProcW, FindWindowExW, GWLP_WNDPROC, GetWindowLongPtrW,
    GetWindowThreadProcessId, SetWindowLongPtrW, WM_DEVICECHANGE, WNDPROC,
};
use windows::core::{PCWSTR, w};

/// The class of the DLL's window (`szWindowClass` in vJoyInterface.cpp).
const CLASS: PCWSTR = w!("win32app_vJoyInterface_DLL");

/// The DLL's own window procedure, once [`filter`] stands in front of it.
static ITS_OWN: AtomicIsize = AtomicIsize::new(0);
static DONE: AtomicBool = AtomicBool::new(false);

/// Puts [`filter`] in front of the DLL's window, once per process. The window is there from the first device taken.
/// False: no such window (a DLL made otherwise): a device lost is taken again as before.
pub(crate) fn guard() -> bool {
    if DONE.swap(true, Ordering::SeqCst) {
        return true;
    }
    let Some(window) = find() else {
        DONE.store(false, Ordering::SeqCst);
        return false;
    };
    // SAFETY: a window of our own process; its procedure is kept before ours can be called, and the DLL stays loaded
    // for the app's life.
    unsafe {
        ITS_OWN.store(GetWindowLongPtrW(window, GWLP_WNDPROC), Ordering::SeqCst);
        SetWindowLongPtrW(window, GWLP_WNDPROC, filter as *const () as isize);
    }
    true
}

/// The DLL's window in this process: another feeder has one of the same class.
fn find() -> Option<HWND> {
    // SAFETY: plain queries, nothing kept.
    unsafe {
        let mut last = None;
        while let Ok(window) = FindWindowExW(None, last, CLASS, None) {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() {
                return Some(window);
            }
            last = Some(window);
        }
    }
    None
}

/// Whether a device message is one the DLL asked for: about vJoy's interfaces or a handle of its own. Anything else
/// (a serial port, a drive) went to every window.
fn asked_for(kind: DEV_BROADCAST_HDR_DEVICE_TYPE) -> bool {
    kind == DBT_DEVTYP_DEVICEINTERFACE || kind == DBT_DEVTYP_HANDLE
}

unsafe extern "system" fn filter(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_DEVICECHANGE {
        // SAFETY: with a device message, `lparam` is null or points to a header, for the time of the call.
        let header = unsafe { (lparam.0 as *const DEV_BROADCAST_HDR).as_ref() };
        if header.is_some_and(|h| !asked_for(h.dbch_devicetype)) {
            return LRESULT(1);
        }
    }
    let own = ITS_OWN.load(Ordering::SeqCst);
    if own == 0 {
        // SAFETY: this very message, handed on.
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // SAFETY: the procedure Windows gave for this window, never changed since.
    unsafe {
        let own = std::mem::transmute::<isize, WNDPROC>(own);
        CallWindowProcW(own, window, message, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{
        DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_PORT, DBT_DEVTYP_VOLUME, DEV_BROADCAST_PORT_W,
        SendMessageW,
    };

    use super::*;
    use crate::VJoyStatus;
    use crate::vjoy::{VJoy, VJoyOutput};

    #[test]
    fn only_vjoys_own_devices_get_through() {
        assert!(asked_for(DBT_DEVTYP_DEVICEINTERFACE));
        assert!(asked_for(DBT_DEVTYP_HANDLE));
        assert!(!asked_for(DBT_DEVTYP_PORT), "a Loupedeck");
        assert!(!asked_for(DBT_DEVTYP_VOLUME), "a USB key");
    }

    /// Tells the DLL's window, as Windows does, that a serial port left.
    fn a_port_leaves(window: HWND) {
        let port = DEV_BROADCAST_PORT_W {
            dbcp_size: size_of::<DEV_BROADCAST_PORT_W>() as u32,
            dbcp_devicetype: DBT_DEVTYP_PORT.0,
            ..Default::default()
        };
        let (event, data) = (
            WPARAM(DBT_DEVICEREMOVECOMPLETE as usize),
            LPARAM(&raw const port as isize),
        );
        // SAFETY: a window of our own process, `port` alive until it answers.
        unsafe { SendMessageW(window, WM_DEVICECHANGE, Some(event), Some(data)) };
    }

    /// On the real vJoy: `cargo test -p sidestick-output -- --ignored --nocapture a_port_leaving`. It takes the first free
    /// device and gives it back; nothing is pressed.
    #[test]
    #[ignore = "takes a vJoy device: by hand, every other feeder closed"]
    fn a_port_leaving_keeps_vjoy_ours() {
        let vjoy = VJoy::load().unwrap();
        let free = (vjoy.devices().into_iter()).find(|d| d.status == VJoyStatus::Free);
        let id = free.expect("a free vJoy device").id;
        let status = || vjoy.device(id).status;
        let held = VJoyOutput::open(vjoy.clone(), &[id]).unwrap();
        let window = find().expect("the DLL's window");
        a_port_leaves(window);
        assert_eq!(status(), VJoyStatus::Ours, "with the filter");
        // The DLL alone, to see that it's the cause.
        let own = ITS_OWN.load(Ordering::SeqCst);
        // SAFETY: the DLL's own procedure back on its own window.
        unsafe { SetWindowLongPtrW(window, GWLP_WNDPROC, own) };
        a_port_leaves(window);
        println!("vJoy {}: {:?} without the filter", id.0, status());
        assert_eq!(status(), VJoyStatus::Free, "without the filter");
        drop(held);
    }
}
