//! Which program is in front (SideStick: profile switching, DESIGN.md "Profiles linked to executables"), and which
//! programs have a window (SideStick: `link`).
//!
//! Read-only, the way `trace` does it (good citizen rule): an out-of-context event hook on foreground changes
//! (nothing injected anywhere), and the exe path asked with the least rights there are. A program whose path
//! can't be read (a game running as admin or behind anti-cheat, P11) is known by its exe name only.

use std::cell::{Cell, RefCell};
use std::panic::catch_unwind;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EnumWindows, GW_OWNER, GWL_EXSTYLE,
    GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, KillTimer, MSG, PostQuitMessage, PostThreadMessageW,
    SetTimer, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT, WM_TIMER,
    WS_EX_TOOLWINDOW,
};

use super::process::{process_info, snapshot, window_title};
use crate::{ForegroundSource, Program};

/// The program a window belongs to.
fn program_of_window(hwnd: HWND) -> Option<Program> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return None;
    }
    let path = process_info(pid).path;
    let name = match &path {
        Some(p) => p.rsplit(['\\', '/']).next().unwrap_or(p).to_string(),
        // P11: the path is hidden from us, the process list still has the name.
        None => snapshot().remove(&pid).map(|p| p.name)?,
    };
    Some(Program {
        pid,
        path,
        name,
        title: window_title(hwnd),
        fullscreen: covers_its_screen(hwnd),
    })
}

/// For testing a host's restarts (SideStick `run --panic-thread watcher`): the watcher thread crashes this long
/// after each start. 0: never.
static TEST_CRASH_AFTER_MS: AtomicU64 = AtomicU64::new(0);

/// Makes every watcher thread crash on purpose this long after it starts, to test what the host does then.
#[doc(hidden)]
pub fn crash_for_tests_after(after: Duration) {
    TEST_CRASH_AFTER_MS.store(after.as_millis().max(1) as u64, Ordering::Relaxed);
}

// Each watcher's state lives on its own thread, so several watchers in one process (a host using `watch_games` and
// a `Watcher` of its own) don't take each other's channel: the event hook and the timer both run on the thread that
// set them up.
thread_local! {
    static SENDER: RefCell<Option<Sender<Option<Program>>>> = const { RefCell::new(None) };
    /// The window last sent (0: none), so each change is sent once.
    static LAST: Cell<usize> = const { Cell::new(0) };
}

/// How often the watcher asks Windows itself what's in front, besides the event: Windows doesn't always send it
/// (seen on a real PC: after a few quick alt-tabs, keys went to the wrong window and none to the game).
const RECHECK_MS: u32 = 250;

/// Sends the program of the window in front now, if it changed since the last one sent. No window in front (the
/// lock screen, a UAC prompt, nothing focused) or one we can't place is sent as `None`: nothing in front.
fn send_front() {
    let hwnd = unsafe { GetForegroundWindow() };
    if LAST.get() == hwnd as usize {
        return;
    }
    let program = if hwnd.is_null() {
        None
    } else {
        program_of_window(hwnd)
    };
    SENDER.with_borrow(|sender| {
        if let Some(tx) = sender {
            LAST.set(hwnd as usize);
            let _ = tx.send(program);
        }
    });
}

/// Sends the program in front now, and again every time another one comes to the front (`None`: nothing in
/// front), until dropped.
#[derive(Debug)]
pub struct Watcher {
    pub changes: Receiver<Option<Program>>,
    thread: u32,
    /// Its thread only ends when dropped, or when it stopped working.
    handle: Option<JoinHandle<()>>,
}

impl Watcher {
    /// Whether its thread stopped working (said once): a panic, or Windows refusing its messages. Any end counts:
    /// only a drop ends it otherwise. It holds no state, so it can be started again.
    pub fn crashed(&mut self) -> bool {
        if !self.handle.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let _ = self.handle.take().map(JoinHandle::join);
        true
    }

    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let (id_tx, id_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("foreground watcher".into())
            .spawn(move || unsafe {
                let started = Instant::now();
                SENDER.set(Some(tx));
                send_front();
                let _ = id_tx.send(GetCurrentThreadId());
                let hook = SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    null_mut(),
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                );
                // A thread timer: WM_TIMER lands in this thread's queue.
                let timer = SetTimer(null_mut(), 0, RECHECK_MS, None);
                let mut msg: MSG = std::mem::zeroed();
                // 0: WM_QUIT (dropped, or the callback crashed); -1: Windows refused, the thread ends as crashed.
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    if msg.message == WM_TIMER {
                        let after = TEST_CRASH_AFTER_MS.load(Ordering::Relaxed);
                        if after > 0 && started.elapsed() >= Duration::from_millis(after) {
                            panic!("test crash (foreground watcher)");
                        }
                        send_front();
                        continue;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                KillTimer(null_mut(), timer);
                if !hook.is_null() {
                    UnhookWinEvent(hook);
                }
            })
            .ok();
        Self {
            changes: rx,
            thread: id_rx.recv().unwrap_or(0),
            handle,
        }
    }
}

impl ForegroundSource for Watcher {
    fn take_changes(&mut self) -> Vec<Option<Program>> {
        self.changes.try_iter().collect()
    }

    fn crashed(&mut self) -> bool {
        Watcher::crashed(self)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
    }
}

extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // What's in front by the time we look, not the event's window: events can come late, after the next change.
    // A panic can't unwind through Windows (it would abort the app, outputs left as they are): the hook has
    // written the crash file, the thread ends and is seen as crashed.
    if catch_unwind(send_front).is_err() {
        unsafe { PostQuitMessage(0) };
    }
}

/// The programs with a visible main window, front to back, one entry per program.
pub fn visible_programs() -> Vec<Program> {
    unsafe extern "system" fn collect(hwnd: HWND, list: LPARAM) -> i32 {
        unsafe {
            let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            let owned = !GetWindow(hwnd, GW_OWNER).is_null();
            if IsWindowVisible(hwnd) != 0 && !tool && !owned && !window_title(hwnd).is_empty() {
                (*(list as *mut Vec<HWND>)).push(hwnd);
            }
        }
        1
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), &mut hwnds as *mut _ as LPARAM) };
    let mut out: Vec<Program> = Vec::new();
    for p in hwnds.into_iter().filter_map(program_of_window) {
        if !out.iter().any(|o| o.pid == p.pid) {
            out.push(p);
        }
    }
    out
}

/// Whether a window covers at least 95% of the screen it's on (fullscreen, or borderless windowed).
fn covers_its_screen(hwnd: HWND) -> bool {
    unsafe {
        let mut window: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut window) == 0 {
            return false;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) == 0 {
            return false;
        }
        let area =
            |r: &RECT| i64::from(r.right - r.left).max(0) * i64::from(r.bottom - r.top).max(0);
        let m = info.rcMonitor;
        let overlap = RECT {
            left: window.left.max(m.left),
            top: window.top.max(m.top),
            right: window.right.min(m.right),
            bottom: window.bottom.min(m.bottom),
        };
        let screen = area(&m);
        screen > 0 && area(&overlap) * 100 >= screen * 95
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_watchers_both_work() {
        // Each sends what's in front at start (on a desktop-less CI runner: nothing, `None`), on its own channel.
        let mut first = Watcher::start();
        let second = Watcher::start();
        let wait = Duration::from_secs(2);
        assert!(first.changes.recv_timeout(wait).is_ok());
        assert!(second.changes.recv_timeout(wait).is_ok());
        // The second one ending leaves the first one running, still holding its channel.
        drop(second);
        thread::sleep(Duration::from_millis(3 * u64::from(RECHECK_MS)));
        assert!(!first.crashed());
        // Still connected. A real window change meanwhile (someone at the PC) is a message, not a failure: drain them.
        loop {
            match first.changes.try_recv() {
                Ok(_) => continue,
                Err(e) => {
                    assert_eq!(e, mpsc::TryRecvError::Empty, "its channel still held");
                    break;
                }
            }
        }
    }
}
