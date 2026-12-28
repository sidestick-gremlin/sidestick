//! One app per PC (EDGE_CASES E4). The first launch holds a named Windows mutex for its life and listens on a named
//! event; a second launch finds the mutex, sets the event (the first one's window comes to the front, out of the tray if
//! need be) and ends at once. Windows drops both with their process, a crash included.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

/// Per logon session: one user's app.
const APP: &str = "Local\\SideStick-app";
const OPEN: &str = "Local\\SideStick-open";
/// Held while a new version puts its files in place.
const UPDATE: &str = "Local\\SideStick-update";

/// A second launch asked for the window since the last look.
static ASKED: AtomicBool = AtomicBool::new(false);
/// This process is the first launch: it holds the app's mutex.
static OURS: AtomicBool = AtomicBool::new(false);

/// Another copy of the app (the window, in the tray or not) lives, not this process: a command run beside it (`doctor`,
/// `run`) must not read its session log, still open, as a session that ended badly.
pub fn another_runs() -> bool {
    !OURS.load(Ordering::Relaxed) && running()
}

/// The window open now, woken when a second launch asks (none: in the tray, which looks every second).
static WINDOW: Mutex<Option<egui::Context>> = Mutex::new(None);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// What a launch found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    /// The first one: it listens from now on.
    First,
    /// A second one: the first one's window was asked for (end now).
    Woken,
    /// A second one, the first run as administrator: Windows refuses us its mutex or its event, so its window can't
    /// be asked for. Said in a message box ([`say_admin_runs`]), then end.
    AdminRuns,
}

/// Looks for a first launch: none, and this one is it (it listens from now on), or a second one (end now).
pub fn first() -> Launch {
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    let app = wide(APP);
    // SAFETY: a valid, NUL-terminated name, no security attributes; kept for the process's life (never closed).
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, app.as_ptr()) };
    // SAFETY: read right after the call that set it.
    let error = unsafe { GetLastError() };
    // An admin copy's mutex: its high integrity and admin-only access refuse a normal launch.
    if mutex.is_null() && error == ERROR_ACCESS_DENIED {
        return Launch::AdminRuns;
    }
    if !mutex.is_null() && error == ERROR_ALREADY_EXISTS {
        return wake_the_first();
    }
    OURS.store(!mutex.is_null(), Ordering::Relaxed);
    let open = wide(OPEN);
    // SAFETY: an auto-reset event, not set, kept for the process's life.
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, open.as_ptr()) };
    if !event.is_null() {
        let event = event as usize; // a handle is a number: sent to the thread as one
        let _ = std::thread::Builder::new()
            .name("second launch".into())
            .spawn(move || listen(event as HANDLE));
    }
    Launch::First
}

/// A second launch while the first runs as administrator: a Windows message box says so, since no
/// window of ours opens. Running as admin is never needed (EDGE_CASES K1).
pub fn say_admin_runs(words: &crate::i18n::Words) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW};
    let title = wide(&words.get("app.name", &[]));
    let text = wide(&words.get("single.admin_runs", &[]));
    // SAFETY: valid NUL-terminated texts, no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONWARNING,
        )
    };
}

/// The app runs (its window or the tray), a copy run as admin included: for the CLI commands that must not write the
/// app's files under it (`restore`). Takes nothing: only looks for the first launch's mutex.
pub fn running() -> bool {
    held(APP)
}

/// SideStick is replacing itself: a launch meanwhile ends at once, the new version opens by itself in a moment.
pub fn updating() -> bool {
    held(UPDATE)
}

/// The mark [`updating`] looks for, gone when dropped or with its process.
#[derive(Debug)]
pub struct Update(HANDLE);

impl Update {
    pub fn mark() -> Self {
        let name = wide(UPDATE);
        // SAFETY: a valid, NUL-terminated name, no security attributes.
        Self(unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) })
    }
}

impl Drop for Update {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle made in `mark`, closed once.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
        }
    }
}

/// Whether a process holds this mutex.
fn held(name: &str) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED};
    use windows_sys::Win32::System::Threading::OpenMutexW;
    // SYNCHRONIZE, a standard access right (winnt.h): enough to find the mutex.
    const SYNCHRONIZE: u32 = 0x0010_0000;
    let app = wide(name);
    // SAFETY: a valid, NUL-terminated name; the handle, if any, closed at once.
    unsafe {
        let mutex = OpenMutexW(SYNCHRONIZE, 0, app.as_ptr());
        if mutex.is_null() {
            // An admin copy's mutex refuses us: it's there all the same.
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        CloseHandle(mutex);
        true
    }
}

/// Asks the SideStick that runs for its window, as a second launch does: it comes to the front, out of the taskbar or the tray.
/// Nobody there: nothing.
pub fn wake() {
    let _ = wake_the_first();
}

/// The second launch: the first one may take the foreground (the user just launched us: we may hand it over), then
/// its event is set. [`Launch::AdminRuns`] only when Windows refuses us the event (the first one runs as admin); not
/// there yet is a first launch between its mutex and its event (a double-click): looked for again a moment, then this
/// launch just ends.
fn wake_the_first() -> Launch {
    use windows_sys::Win32::Foundation::ERROR_ACCESS_DENIED;
    const TRIES: u32 = 10;
    const WAIT: std::time::Duration = std::time::Duration::from_millis(50);
    let open = wide(OPEN);
    // SAFETY: plain calls with a valid name; the handle is closed by the process ending a moment later.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    for _ in 0..TRIES {
        // SAFETY: as above; the error read right after the call that set it.
        let (event, error) = unsafe {
            let event = OpenEventW(EVENT_MODIFY_STATE, 0, open.as_ptr());
            (event, GetLastError())
        };
        if !event.is_null() {
            // SAFETY: the event just opened.
            unsafe { SetEvent(event) };
            return Launch::Woken;
        }
        if error == ERROR_ACCESS_DENIED {
            return Launch::AdminRuns;
        }
        std::thread::sleep(WAIT);
    }
    Launch::Woken
}

fn listen(event: HANDLE) {
    loop {
        // SAFETY: our own event, never closed while the process runs.
        if unsafe { WaitForSingleObject(event, INFINITE) } != 0 {
            return;
        }
        ASKED.store(true, Ordering::Relaxed);
        if let Ok(w) = WINDOW.lock()
            && let Some(ctx) = w.as_ref()
        {
            ctx.request_repaint();
        }
    }
}

/// Whether a second launch asked for the window since the last look (then: no more until it asks again).
pub fn asked() -> bool {
    ASKED.swap(false, Ordering::Relaxed)
}

/// The window open now (`None`: in the tray, or crashed): a second launch wakes it.
pub fn set_window(ctx: Option<egui::Context>) {
    if let Ok(mut w) = WINDOW.lock() {
        *w = ctx;
    }
}
