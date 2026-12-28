//! Launch trace (EDGE_CASES P13): logs process starts / exits and foreground window changes while a game launches, to
//! see which processes and windows take part.
//!
//! Good citizen rule (DESIGN.md): only read-only, low-rights queries.
//! - Foreground changes: `SetWinEventHook`, out of context (nothing injected into other processes).
//! - Processes: a ToolHelp snapshot every `interval_ms`, diffed with the previous one. WMI / ETW process events
//!   would need admin, so we poll; a process that lives shorter than one interval can be missed.
//! - Exe path and elevation: `PROCESS_QUERY_LIMITED_INFORMATION` + `TOKEN_QUERY`. Protected processes
//!   (anti-cheat) may refuse: logged as unknown.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::mem::zeroed;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use sidestick_game_detect::windows::process::{Proc, process_info, snapshot, window_title};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, DispatchMessageW, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_FOREGROUND,
    GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, MSG, OBJID_WINDOW,
    PostThreadMessageW, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_QUIT,
};

/// Shared by the event hook callback (main thread) and the process poller thread.
static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
/// Thread running the message loop, so the Ctrl+C handler can stop it.
static MAIN_THREAD: AtomicU32 = AtomicU32::new(0);

pub fn run(out: Option<PathBuf>, interval_ms: u64) -> io::Result<()> {
    let path = out.unwrap_or_else(|| PathBuf::from(format!("trace-{}.log", file_stamp())));
    let file = File::create(&path)?;
    let mut log = Log {
        start: Instant::now(),
        file: BufWriter::new(file),
        last_title: None,
    };
    log.raw(&format!(
        "# SideStick launch trace, started {}",
        date_stamp()
    ));
    log.raw("# time          elapsed  event  details");
    let _ = LOG.set(Mutex::new(log));
    println!(
        "Tracing to {}. Start the game now; press Ctrl+C to stop.",
        path.display()
    );

    // Starting point: what's in front now, and how many processes already run (not listed: noise).
    let mut procs = snapshot();
    write(
        "INFO",
        &format!("{} processes already running", procs.len()),
    );
    let fg = unsafe { GetForegroundWindow() };
    if !fg.is_null() {
        log_foreground(fg);
    }

    let stop = Arc::new(AtomicBool::new(false));
    let poller = {
        let stop = Arc::clone(&stop);
        let interval = Duration::from_millis(interval_ms.max(10));
        thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                thread::sleep(interval);
                let now = snapshot();
                let (started, exited) = diff(&procs, &now);
                for pid in exited {
                    write("EXIT", &format!("pid={pid} {}", procs[&pid].name));
                }
                for pid in started {
                    let p = &now[&pid];
                    let parent = match now.get(&p.parent).or_else(|| procs.get(&p.parent)) {
                        Some(pp) => format!("{} ({})", p.parent, pp.name),
                        None => p.parent.to_string(),
                    };
                    let info = process_info(pid);
                    let path = info.path.unwrap_or_else(|| p.name.clone());
                    write(
                        "START",
                        &format!(
                            "pid={pid} parent={parent} elevated={} {path}",
                            yes_no(info.elevated)
                        ),
                    );
                }
                procs = now;
            }
        })
    };

    unsafe {
        MAIN_THREAD.store(GetCurrentThreadId(), Ordering::Relaxed);
        SetConsoleCtrlHandler(Some(on_ctrl), 1);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let hooks: [HWINEVENTHOOK; 2] = [
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(on_event),
                0,
                0,
                flags,
            ),
            SetWinEventHook(
                EVENT_OBJECT_NAMECHANGE,
                EVENT_OBJECT_NAMECHANGE,
                null_mut(),
                Some(on_event),
                0,
                0,
                flags,
            ),
        ];
        if hooks.iter().any(|h| h.is_null()) {
            return Err(io::Error::last_os_error());
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        for h in hooks {
            UnhookWinEvent(h);
        }
    }

    stop.store(true, Ordering::Relaxed);
    let _ = poller.join();
    write("INFO", "trace stopped");
    println!("Saved to {}", path.display());
    Ok(())
}

struct Log {
    start: Instant,
    file: BufWriter<File>,
    /// Last foreground window and title logged, to skip repeated title events.
    last_title: Option<(isize, String)>,
}

impl Log {
    fn raw(&mut self, line: &str) {
        println!("{line}");
        // Flushed every line: the trace stays readable even if the window is just closed.
        let _ = writeln!(self.file, "{line}");
        let _ = self.file.flush();
    }

    fn event(&mut self, kind: &str, details: &str) {
        let elapsed = self.start.elapsed().as_secs_f64();
        self.raw(&format!(
            "{}  {elapsed:>9.3}s  {kind:<5}  {details}",
            clock()
        ));
    }
}

fn write(kind: &str, details: &str) {
    if let Some(log) = LOG.get() {
        log.lock()
            .unwrap_or_else(|e| e.into_inner())
            .event(kind, details);
    }
}

extern "system" fn on_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _: u32,
    _: u32,
) {
    if hwnd.is_null() {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND => log_foreground(hwnd),
        // Title changes of the foreground window only (a splash screen turning into the game window, say).
        EVENT_OBJECT_NAMECHANGE
            if id_object == OBJID_WINDOW
                && id_child == CHILDID_SELF as i32
                && hwnd == unsafe { GetForegroundWindow() } =>
        {
            let title = window_title(hwnd);
            let Some(log) = LOG.get() else { return };
            let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
            if log.last_title.as_ref() != Some(&(hwnd as isize, title.clone())) {
                log.event("TITLE", &format!("\"{title}\""));
                log.last_title = Some((hwnd as isize, title));
            }
        }
        _ => {}
    }
}

fn log_foreground(hwnd: HWND) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let info = process_info(pid);
    let title = window_title(hwnd);
    let details = format!(
        "pid={pid} elevated={} class={} \"{title}\" {}",
        yes_no(info.elevated),
        window_class(hwnd),
        info.path.as_deref().unwrap_or("?"),
    );
    let Some(log) = LOG.get() else { return };
    let mut log = log.lock().unwrap_or_else(|e| e.into_inner());
    log.event("FG", &details);
    log.last_title = Some((hwnd as isize, title));
}

extern "system" fn on_ctrl(_: u32) -> i32 {
    unsafe { PostThreadMessageW(MAIN_THREAD.load(Ordering::Relaxed), WM_QUIT, 0, 0) };
    1 // handled: let the message loop end and the trace close cleanly
}

/// Processes started and exited between two snapshots, sorted by pid.
/// A reused pid with another process behind it counts as an exit plus a start.
fn diff(old: &HashMap<u32, Proc>, new: &HashMap<u32, Proc>) -> (Vec<u32>, Vec<u32>) {
    let mut started: Vec<u32> = new
        .iter()
        .filter(|&(pid, p)| old.get(pid) != Some(p))
        .map(|(&pid, _)| pid)
        .collect();
    let mut exited: Vec<u32> = old
        .iter()
        .filter(|&(pid, p)| new.get(pid) != Some(p))
        .map(|(&pid, _)| pid)
        .collect();
    started.sort_unstable();
    exited.sort_unstable();
    (started, exited)
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn yes_no(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "yes",
        Some(false) => "no",
        None => "?",
    }
}

fn local_time() -> windows_sys::Win32::Foundation::SYSTEMTIME {
    let mut t = unsafe { zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t
}

fn clock() -> String {
    let t = local_time();
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

fn date_stamp() -> String {
    let t = local_time();
    format!(
        "{}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

fn file_stamp() -> String {
    let t = local_time();
    format!(
        "{}{:02}{:02}-{:02}{:02}{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn procs(list: &[(u32, &str, u32)]) -> HashMap<u32, Proc> {
        list.iter()
            .map(|&(pid, name, parent)| {
                (
                    pid,
                    Proc {
                        name: name.into(),
                        parent,
                    },
                )
            })
            .collect()
    }

    #[test]
    fn diff_finds_started_and_exited() {
        let old = procs(&[(1, "a.exe", 0), (2, "b.exe", 1)]);
        let new = procs(&[(1, "a.exe", 0), (3, "c.exe", 1), (4, "d.exe", 3)]);
        assert_eq!(diff(&old, &new), (vec![3, 4], vec![2]));
    }

    #[test]
    fn diff_treats_reused_pid_as_exit_and_start() {
        let old = procs(&[(7, "launcher.exe", 1)]);
        let new = procs(&[(7, "game.exe", 5)]);
        assert_eq!(diff(&old, &new), (vec![7], vec![7]));
    }

    #[test]
    fn diff_of_identical_snapshots_is_empty() {
        let old = procs(&[(1, "a.exe", 0)]);
        assert_eq!(diff(&old, &old.clone()), (vec![], vec![]));
    }
}
