//! The tray dot (DESIGN.md GUI "Views and navigation" point 4, "The app lives in the tray"), always there (the quit
//! question's Go to the tray, DESIGN.md "Quitting"): a dot, there Off too, in the worst problem's color, else green On
//! and gray Off. The rules: [`crate::tray_rule`].
//!
//! **The dot has a thread of its own**, with its own Windows message loop, reading the engine's state as the window
//! does ([`DotHandle`]): window or not (closed to the tray, crashed), the dot keeps up and its menu answers. What
//! the menu and a click ask goes to the GUI's thread ([`Ask`]), which opens a window, switches off or quits: the
//! window while one is open (woken at once), the wait in the tray otherwise (`window.rs`).

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui;
use sidestick_core::level::Level;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::i18n::Words;
use crate::model::{Command, DotHandle, EngineState};

const OPEN: &str = "open";
const SWITCH_OFF: &str = "switch_off";
const QUIT: &str = "quit";
/// The startup choices (DESIGN.md "Settings", startup: in the tray menu after first run).
const STARTUP: [(&str, crate::first_run::Choice, &str); 3] = [
    (
        "start_on",
        crate::first_run::Choice::StartOn,
        "tray.start_on",
    ),
    (
        "start_in_tray",
        crate::first_run::Choice::StartInTray,
        "tray.start_in_tray",
    ),
    (
        "hide_on_switch",
        crate::first_run::Choice::Tray,
        "tray.hide_on_switch",
    ),
];
/// The icon's size in pixels: Windows scales it to the tray's.
const SIZE: u32 = 32;
/// How often the dot looks at the engine (as the hidden window did): its color, its hover's numbers.
const LOOK_EVERY_MS: u32 = 1000;
/// How long Windows shutting down waits for the switch off (EDGE_CASES E5): under the 5 s Windows gives before it
/// says an app holds the shutdown up.
const END_WAIT: std::time::Duration = std::time::Duration::from_secs(4);

/// What the dot's menu (or a left click) asks of the GUI's thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// "Open" or a left click: a window in front, on home (it's open already: brought to the front).
    Open,
    /// "Switch off": switched off, the window in front (its reason shows).
    SwitchOff,
    /// "Quit": the app switches off and ends, as the window's ✕ does.
    Quit,
}

/// The dot's thread, while the app runs; dropped, the dot leaves the tray and the thread ends.
pub struct Dot {
    thread: u32,
    join: Option<std::thread::JoinHandle<()>>,
    /// What the menu asked, oldest first.
    pub asks: Receiver<Ask>,
    /// The window open now, woken when the menu asks something.
    window: Arc<Mutex<Option<egui::Context>>>,
    /// A window crashed and no new one is open yet: orange, its hover says so.
    crashed: Arc<AtomicBool>,
}

impl Dot {
    /// The dot shows (its thread started), or why it can't: then there's no tray at all (never in the tray
    /// without the dot, the only way back).
    /// `commands`: to the controller, for switching off when Windows shuts down (EDGE_CASES E5); let go with the
    /// thread, at the app's end (the controller waits for every sender to go).
    pub fn start(handle: DotHandle, commands: Sender<Command>) -> Result<Self, String> {
        let (asks_tx, asks) = std::sync::mpsc::channel();
        let (made_tx, made) = std::sync::mpsc::channel();
        let window: Arc<Mutex<Option<egui::Context>>> = Arc::default();
        let crashed = Arc::new(AtomicBool::new(false));
        let (w, c) = (Arc::clone(&window), Arc::clone(&crashed));
        let join = std::thread::Builder::new()
            .name("tray".into())
            .spawn(move || dot_thread(handle, commands, asks_tx, w, c, made_tx))
            .map_err(|e| e.to_string())?;
        match made.recv() {
            Ok(Ok(thread)) => Ok(Self {
                thread,
                join: Some(join),
                asks,
                window,
                crashed,
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => Err("the tray's thread ended before its dot showed".into()),
        }
    }

    /// The window open now (`None`: in the tray, or crashed): the menu wakes it.
    pub fn set_window(&self, ctx: Option<egui::Context>) {
        if let Ok(mut w) = self.window.lock() {
            *w = ctx;
        }
    }

    /// A window crashed, no new one open yet (`true`), or a new one opened (`false`).
    pub fn set_crashed(&self, crashed: bool) {
        self.crashed.store(crashed, Ordering::Relaxed);
    }
}

impl Drop for Dot {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
        // SAFETY: posts a message to our own thread's queue (made before its id was handed over).
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// The dot's thread: the icon, its menu, a look at the engine once a second, until told to quit.
fn dot_thread(
    handle: DotHandle,
    commands: Sender<Command>,
    asks: Sender<Ask>,
    window: Arc<Mutex<Option<egui::Context>>>,
    crashed: Arc<AtomicBool>,
    made: Sender<Result<u32, String>>,
) {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, SetTimer, TranslateMessage, WM_TIMER,
    };
    let mut tray = match Tray::new(&crate::i18n::current()) {
        Ok(tray) => tray,
        Err(e) => {
            let _ = made.send(Err(e));
            return;
        }
    };
    // What the menu and a click do: handed to the GUI's thread, which is woken (the window, or the wait in the
    // tray, which listens). Called from this thread's message loop.
    let ask = {
        let window = Arc::clone(&window);
        move |a: Ask| {
            let _ = asks.send(a);
            if let Ok(w) = window.lock()
                && let Some(ctx) = w.as_ref()
            {
                ctx.request_repaint();
            }
        }
    };
    let menu_ask = ask.clone();
    let ask_end = ask.clone();
    // A startup choice: flipped from what the controller last said, saved by it; the ticks follow at the next look.
    // Through a slot emptied as this thread ends: the handler itself is never dropped (muda and tray-icon keep it in a
    // set-once static, `set_event_handler(None)` does nothing), and a sender it owned kept the controller waiting
    // for good after Quit, the engine On and the LEDs lit.
    let menu_commands = Arc::new(Mutex::new(Some(commands.clone())));
    let (menu_handle, menu_slot) = (handle.clone(), Arc::clone(&menu_commands));
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(&(_, choice, _)) = STARTUP.iter().find(|(id, _, _)| event.id == *id)
            && let Some(doctor) = menu_handle.home().doctor.as_deref()
        {
            let s = crate::first_run::flip(doctor.startup, choice);
            if let Some(tx) = menu_slot.lock().ok().and_then(|slot| slot.clone()) {
                let _ = tx.send(Command::Startup(s));
            }
            return;
        }
        if event.id == OPEN {
            menu_ask(Ask::Open);
        } else if event.id == SWITCH_OFF {
            menu_ask(Ask::SwitchOff);
        } else if event.id == QUIT {
            menu_ask(Ask::Quit);
        }
    }));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            ask(Ask::Open);
        }
    }));
    let look = |tray: &mut Tray| {
        // The language in use, followed at each look (a pick in the window shows here within a second).
        let words = crate::i18n::current();
        tray.follow_language(&words);
        let state = handle.state();
        let (home, view) = (handle.home(), handle.view());
        let (level, tooltip) = if handle.home_ready() {
            crate::tray_rule::dot_shown(
                &words,
                state,
                &home,
                &view,
                crashed.load(Ordering::Relaxed),
            )
        } else {
            (Level::Gray, words.get("app.name", &[]))
        };
        tray.show(level, crate::tray_rule::running(state), tooltip);
        tray.show_startup(home.doctor.as_deref().map(|d| d.startup));
    };
    look(&mut tray);
    // Windows shutting down or logging off (EDGE_CASES E5): never asked, switched off cleanly before Windows ends
    // the app. On the dot's own messages, window or not.
    let ending = {
        let (handle, asks) = (handle.clone(), ask_end.clone());
        move || {
            // The end line first, then the file; never the console: at a logoff it may be gone, and a write to it
            // there ended the app before the switch off (EDGE_CASES E5, tested 2026-11-23).
            crate::session_ending();
            crate::log_file("Windows is ending the session: switching off");
            let _ = commands.send(Command::SwitchOff);
            // The engine's fail-safe runs as it stops (vJoy neutral, keys up, the LEDs back): the controller says Off
            // once its thread is joined. Windows waits about 5 s before it says an app holds the shutdown up.
            let until = std::time::Instant::now() + END_WAIT;
            while handle.state() != EngineState::Off && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if handle.state() == EngineState::Off {
                crate::log_file("switched off before the session ended");
            } else {
                crate::log_file("still not Off when the wait ended: leaving anyway");
            }
            // Then the app leaves, if Windows gives it the time.
            asks(Ask::Quit);
        }
    };
    let _ending_window = match crate::shutdown::Watch::start(ending) {
        Ok(w) => Some(w),
        Err(e) => {
            crate::log(&format!(
                "no shutdown watch ({e}): a shutdown while On won't switch off first"
            ));
            None
        }
    };
    // SAFETY: a timer for this thread (no window): its WM_TIMER comes through the loop below.
    unsafe { SetTimer(std::ptr::null_mut(), 0, LOOK_EVERY_MS, None) };
    // SAFETY: reads this thread's id.
    let _ = made.send(Ok(unsafe { GetCurrentThreadId() }));
    // SAFETY: a plain message loop on this thread, ended by WM_QUIT (`Dot`'s drop).
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_TIMER && msg.hwnd.is_null() {
                look(&mut tray);
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // The controller ends once every sender is gone: the menu's goes now. (The handlers themselves stay: set once.)
    if let Ok(mut slot) = menu_commands.lock() {
        *slot = None;
    }
    drop(tray);
}

/// The icon, with its menu. Dropped, it leaves the tray.
struct Tray {
    icon: TrayIcon,
    open: MenuItem,
    switch_off: MenuItem,
    quit: MenuItem,
    startup_menu: Submenu,
    /// The language its texts are in.
    language: crate::i18n::Language,
    /// The startup choices' ticks, in [`STARTUP`]'s order.
    startup: Vec<CheckMenuItem>,
    startup_shown: Option<crate::model::Startup>,
    /// What it shows: its level, running (the menu's Switch off), its tooltip. Changed only when it changes.
    shown: Option<(Level, bool, String)>,
}

impl Tray {
    fn new(w: &Words) -> Result<Self, String> {
        let menu = Menu::new();
        let item = |id: &str, key: &str| MenuItem::with_id(id, w.get(key, &[]), true, None);
        let switch_off = item(SWITCH_OFF, "tray.switch_off");
        let startup: Vec<_> = (STARTUP.iter())
            .map(|(id, _, key)| CheckMenuItem::with_id(*id, w.get(key, &[]), true, false, None))
            .collect();
        let items: Vec<&dyn tray_icon::menu::IsMenuItem> = startup
            .iter()
            .map(|i| i as &dyn tray_icon::menu::IsMenuItem)
            .collect();
        let submenu = Submenu::with_items(w.get("tray.startup", &[]), true, &items)
            .map_err(|e| e.to_string())?;
        let open = item(OPEN, "tray.open");
        let quit = item(QUIT, "tray.quit");
        let (sep1, sep2) = (
            PredefinedMenuItem::separator(),
            PredefinedMenuItem::separator(),
        );
        let entries: [&dyn tray_icon::menu::IsMenuItem; 6] =
            [&open, &switch_off, &sep1, &submenu, &sep2, &quit];
        for entry in entries {
            menu.append(entry).map_err(|e| e.to_string())?;
        }
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon(picture(Level::Gray)?)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            icon,
            open,
            switch_off,
            quit,
            startup_menu: submenu,
            language: crate::i18n::language(),
            shown: None,
            startup,
            startup_shown: None,
        })
    }

    /// The dot in `level`'s color ([`crate::tray_rule::color`]), Switch off grayed unless running.
    fn show(&mut self, level: Level, running: bool, tooltip: String) {
        let now = (level, running, tooltip);
        if self.shown.as_ref() == Some(&now) {
            return;
        }
        if self.shown.as_ref().is_none_or(|s| s.0 != level)
            && let Ok(icon) = picture(level)
        {
            let _ = self.icon.set_icon(Some(icon));
        }
        self.switch_off.set_enabled(running);
        let _ = self.icon.set_tooltip(Some(&now.2));
        self.shown = Some(now);
    }
}

impl Tray {
    /// Its menu's texts in the language in use, once it changed (the handlers stay: they go by id).
    fn follow_language(&mut self, w: &Words) {
        let now = crate::i18n::language();
        if now == self.language {
            return;
        }
        self.language = now;
        self.open.set_text(w.get("tray.open", &[]));
        self.switch_off.set_text(w.get("tray.switch_off", &[]));
        self.quit.set_text(w.get("tray.quit", &[]));
        self.startup_menu.set_text(w.get("tray.startup", &[]));
        for (item, (_, _, key)) in self.startup.iter().zip(STARTUP.iter()) {
            item.set_text(w.get(key, &[]));
        }
        // The tooltip too, at the next show.
        self.shown = None;
    }

    /// The startup choices' ticks, as the controller last said (`None` until its first look: left as they are).
    fn show_startup(&mut self, now: Option<crate::model::Startup>) {
        let Some(s) = now else {
            return;
        };
        if self.startup_shown == Some(s) {
            return;
        }
        for (item, on) in self
            .startup
            .iter()
            .zip([s.start_on, s.start_in_tray, s.tray])
        {
            item.set_checked(on);
        }
        self.startup_shown = Some(s);
    }
}

/// The dot, in a level's color (the same as everywhere: `theme::level`).
fn picture(level: Level) -> Result<Icon, String> {
    let c = crate::theme::level(level);
    let rgba = crate::tray_rule::dot(SIZE, [c.r(), c.g(), c.b()]);
    Icon::from_rgba(rgba, SIZE, SIZE).map_err(|e| e.to_string())
}

/// The window's handle, kept at its creation: the window opened behind the game needs Windows itself (winit's
/// show activates), the live output window is its owned window.
static HWND: AtomicIsize = AtomicIsize::new(0);

/// Kept when a window is created.
pub fn keep_handle(handle: &impl raw_window_handle::HasWindowHandle) {
    if let Ok(h) = handle.window_handle()
        && let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw()
    {
        HWND.store(w.hwnd.get(), Ordering::Relaxed);
    }
}

/// The window is gone: no handle.
pub fn forget_handle() {
    HWND.store(0, Ordering::Relaxed);
}

fn hwnd() -> Option<windows_sys::Win32::Foundation::HWND> {
    let h = HWND.load(Ordering::Relaxed);
    (h != 0).then_some(h as windows_sys::Win32::Foundation::HWND)
}

/// The main window's handle (the live output window is its owned window).
pub fn main_hwnd() -> Option<windows_sys::Win32::Foundation::HWND> {
    hwnd()
}

/// The main window takes the focus now, asked of Windows from the live output window's frame (our process has the
/// focus, so Windows lets it). Not a viewport command to the main window: that waits for the main window's own next
/// frame, which doesn't come while the live output gets input under a game's GPU load (Ctrl held: the key repeats,
/// each one redrawing the live output). With the focus, the key repeats go to the main window.
pub fn focus_main() {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if let Some(hwnd) = hwnd() {
        // SAFETY: our own window's handle; a handle gone stale only makes the call fail.
        unsafe { SetForegroundWindow(hwnd) };
    }
}

/// A game runs in exclusive fullscreen (Windows says "D3D full screen"): a window opening behind it waits.
pub fn exclusive_fullscreen() -> bool {
    use windows_sys::Win32::UI::Shell::{
        QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };
    let mut state = 0;
    // SAFETY: writes one value.
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    ok && state == QUNS_RUNNING_D3D_FULL_SCREEN
}

/// The window, still hidden, goes under every window (DESIGN.md "Views and navigation" point 4: after a crash, or
/// opened behind the game from the tray), so its first show, not activated, puts it behind the game, never in
/// front for a moment.
pub fn to_bottom() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    if let Some(hwnd) = hwnd() {
        // SAFETY: our own window's handle, on its own thread.
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
        };
    }
}

/// The open window comes to the front (the dot's "Open" while it's open), un-minimized.
pub fn to_front(ctx: &egui::Context) {
    use egui::ViewportCommand;
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}
