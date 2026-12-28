//! A logoff at the desk (EDGE_CASES E5): sends the window's hidden shutdown watch what Windows sends at a logoff
//! (`WM_QUERYENDSESSION`, then `WM_ENDSESSION` with TRUE), without logging off. With the app On:
//! `cargo run -p sidestick-app --example end_session`. Expect in the session log "Windows is ending the session:
//! switching off", `ended: session_end`, the switch off, and the app gone; the LEDs back, vJoy neutral.

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ENDSESSION_LOGOFF, FindWindowW, SendMessageW, WM_ENDSESSION, WM_QUERYENDSESSION,
    };
    let class: Vec<u16> = "SideStick shutdown watch\0".encode_utf16().collect();
    // SAFETY: looks a top-level window up by its class name; the string lives through the call.
    let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        eprintln!("no shutdown watch found: is the window (`sidestick gui`) running?");
        std::process::exit(1);
    }
    // SAFETY: plain messages to that window; it answers on its own thread's message loop.
    let answer = unsafe { SendMessageW(hwnd, WM_QUERYENDSESSION, 0, ENDSESSION_LOGOFF as isize) };
    println!("WM_QUERYENDSESSION answered {answer} (1: it lets the session end)");
    let started = std::time::Instant::now();
    // SAFETY: as above; returns once the watch has switched off (or its wait ended).
    unsafe { SendMessageW(hwnd, WM_ENDSESSION, 1, ENDSESSION_LOGOFF as isize) };
    println!(
        "WM_ENDSESSION handled in {} ms",
        started.elapsed().as_millis()
    );
}

#[cfg(not(windows))]
fn main() {
    eprintln!("end_session only works on Windows");
}
