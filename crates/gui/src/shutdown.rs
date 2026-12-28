//! Windows shutting down or logging off (EDGE_CASES E5, DESIGN.md "Quitting" point 5): never asked, the app switches
//! off cleanly (vJoy neutral, keys up, the LEDs back) before Windows ends it.
//!
//! winit (under eframe) ignores `WM_QUERYENDSESSION` and `WM_ENDSESSION`, and there may be no eframe window at all (in
//! the tray). So the tray's thread keeps a small hidden window of ours: a plain top-level window, never shown (a
//! message-only window gets no broadcast, the dot's own window belongs to the `tray-icon` crate, and a console exe
//! gets no shutdown ctrl event once user32 is loaded). It answers on that thread's message loop.
//!
//! Windows asks an app only when none of its windows looks hung (a thread that hasn't read its messages for 5 s):
//! otherwise it waits, then ends the whole app unasked. So every thread with a window keeps reading them (the tray's
//! wait: [`recv_answering`]), and the drawing never uses wgpu's OpenGL, whose hidden window never answers (the
//! window's `gpu_drawing`). Nothing on the way out writes to the console: at a logoff it may be gone already, and a
//! write to it ended the app (EDGE_CASES E5, found 2026-11-23).

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WM_ENDSESSION,
    WM_QUERYENDSESSION, WNDCLASSEXW, WS_OVERLAPPED,
};

thread_local! {
    /// What the session ending does, on the thread that made the window.
    static ENDING: RefCell<Option<Box<dyn Fn()>>> = RefCell::new(None);
}

/// The hidden window, while it lives (on the thread that made it, whose message loop runs it).
pub struct Watch {
    hwnd: HWND,
}

impl Watch {
    /// Makes the window on this thread; `ending` runs once Windows says the session ends (`WM_ENDSESSION`, TRUE),
    /// before the window answers: Windows may end the app as soon as it has.
    pub fn start(ending: impl Fn() + 'static) -> Result<Self, String> {
        let class: Vec<u16> = "SideStick shutdown watch\0".encode_utf16().collect();
        // SAFETY: a window class of this process, then a hidden window of it on this thread; the strings outlive
        // both calls (Windows copies the class name).
        let hwnd = unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            let mut wc: WNDCLASSEXW = std::mem::zeroed();
            wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
            wc.lpfnWndProc = Some(proc);
            wc.hInstance = instance;
            wc.lpszClassName = class.as_ptr();
            // Already registered (a second dot in this process): the class is reused.
            let _ = RegisterClassExW(&wc);
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        ENDING.with(|e| *e.borrow_mut() = Some(Box::new(ending)));
        Ok(Self { hwnd })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        ENDING.with(|e| *e.borrow_mut() = None);
        // SAFETY: our own window, destroyed on the thread that made it.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

/// How long a wait in [`recv_answering`] goes without looking at its channel (a message wakes it at once).
const ANSWER_EVERY: std::time::Duration = std::time::Duration::from_millis(50);

/// `rx.recv_timeout(timeout)`, answering meanwhile what other programs send this thread's windows (EDGE_CASES E5).
/// In the tray the GUI's thread waits here, and winit's hidden windows from the last window live on it: a window
/// that doesn't answer within 5 s at a logoff gets the whole app taken for hung and ended, the switch off never run.
/// Every message is handled, the posted ones too: one left unread 5 s is what makes Windows call a window hung
/// (tested 2026-11-23: answering only the sent ones left winit's windows "hung"). winit buffers what its hidden window
/// gets outside its own loop for the next window.
pub fn recv_answering<T>(
    rx: &std::sync::mpsc::Receiver<T>,
    timeout: std::time::Duration,
) -> Result<T, std::sync::mpsc::RecvTimeoutError> {
    use std::sync::mpsc::RecvTimeoutError;
    use std::sync::mpsc::TryRecvError;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjects, PostQuitMessage, QS_ALLINPUT,
    };
    let until = std::time::Instant::now() + timeout;
    // A `WM_QUIT` taken from the queue: kept, and posted back as this returns, for whoever ends this thread's loop.
    // Posted back at once, it would wake every wait again and spin a core.
    let mut quit = None;
    let got = loop {
        answer_messages(&mut quit);
        match rx.try_recv() {
            Ok(v) => break Ok(v),
            Err(TryRecvError::Disconnected) => break Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) => {}
        }
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break Err(RecvTimeoutError::Timeout);
        }
        // A message wait, not a sleep: a thread asleep elsewhere counts as hung once 5 s pass with nothing read,
        // even with its queue empty (tested 2026-11-23). Woken by a message, or after a step to look at `rx`.
        let ms = left.min(ANSWER_EVERY).as_millis() as u32;
        // SAFETY: no handles; waits on this thread's message queue.
        unsafe { MsgWaitForMultipleObjects(0, std::ptr::null(), 0, ms, QS_ALLINPUT) };
    };
    if let Some(code) = quit {
        // SAFETY: posts a quit to this thread's own queue.
        unsafe { PostQuitMessage(code) };
    }
    got
}

/// Handles every message waiting for this thread's windows, never waiting. A `WM_QUIT` goes in `quit`.
fn answer_messages(quit: &mut Option<i32>) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WM_QUIT,
    };
    // SAFETY: `msg` a valid out pointer; any window of this thread; a message just taken from the queue.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                *quit = Some(msg.wParam as i32);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // Never holds the shutdown up.
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                ENDING.with(|e| {
                    if let Some(ending) = e.borrow().as_ref() {
                        ending();
                    }
                });
            }
            0
        }
        // SAFETY: Windows' default for the rest.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
