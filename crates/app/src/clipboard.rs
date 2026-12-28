//! Text to Windows' clipboard, for the doctor's "Copy path and open HidHide". Our egui build has no clipboard of its
//! own (eframe's `clipboard` feature pulls ~30 crates and the BSL-1.0 licence): a few Win32 calls instead.

use std::time::Duration;

/// Puts `text` on the clipboard. `Err`: why not (another program kept it open, out of memory). Dev builds:
/// `SIDESTICK_FAKE_COPY=fail` fails every copy, to try what the app then says.
pub fn copy(text: &str) -> Result<(), String> {
    #[cfg(debug_assertions)]
    if std::env::var("SIDESTICK_FAKE_COPY").as_deref() == Ok("fail") {
        return Err("SIDESTICK_FAKE_COPY=fail".into());
    }
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // Another program (clipboard history, say) may hold it a moment: a few tries.
    let mut opened = false;
    for _ in 0..10 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if !opened {
        return Err("another program keeps the clipboard open".into());
    }
    // SAFETY: the clipboard is open; the memory is ours until SetClipboardData takes it (freed if it doesn't).
    let result = unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        let to = if memory.is_null() {
            std::ptr::null_mut()
        } else {
            GlobalLock(memory).cast::<u16>()
        };
        if to.is_null() {
            if !memory.is_null() {
                GlobalFree(memory);
            }
            Err("out of memory".to_string())
        } else {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), to, wide.len());
            GlobalUnlock(memory);
            EmptyClipboard();
            if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                GlobalFree(memory);
                Err("Windows refused the text".to_string())
            } else {
                Ok(())
            }
        }
    };
    unsafe { CloseClipboard() };
    result
}
