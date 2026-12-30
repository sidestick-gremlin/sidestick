//! The window (eframe, wgpu): the header (profile, Switch on / off), the status bar (state, vJoy, the bell), the
//! notifications column (collapsed by default) and the toasts (bottom left), around the main view. DESIGN.md
//! "GUI", views and navigation; the main view is home.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Frame,
    Layout, Margin, RichText, Stroke,
};
use sidestick_core::input::DeviceId;
use sidestick_core::notice::StopCause;

use crate::device::{self, DeviceUi};
use crate::home::{self, HomeUi};
use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{Command, DeviceView, EngineState, EngineView, GuiSide, HomeView, LiveInputs};
use crate::notifications::{ClearStage, Notifications, Toast};
use crate::theme::SizedText;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};
use crate::tray_rule::TrayRule;
use crate::tutorial::{self, Area, Live, Tips, place};
use crate::wording::word;
use sidestick_core::level::Level;

/// How often the window looks at the engine's state while nothing else happens: the engine stores a new view
/// twice a second.
const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The engine's wakes ask for a frame this soon: one frame each (egui draws twice for a request with no delay).
const WAKE_DELAY: Duration = Duration::from_millis(1);
pub(crate) const TOAST_WIDTH: f32 = 300.0;
/// Room kept above the toast stack for its "+N in the bell" pill.
const PILL_ROOM: f32 = 24.0;
const COLUMN_WIDTH: f32 = 280.0;
/// A tip's box (DESIGN.md "Tutorials").
const TIP_SIZE: egui::Vec2 = egui::Vec2::new(340.0, 170.0);

/// How the app ended, for its end line (DESIGN.md "The doctor" point 9, step 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// The dot's Quit (Windows' session end too: its end line is written at once, before).
    Quit,
    /// The window closed.
    Closed,
    /// Stopped to be safe (`why`: in the CLI's English): the window crashed too often, or a new one wouldn't open.
    GaveUp { cause: StopCause, why: String },
}

/// Opens the window; returns when the app ends (the window's ✕, or the dot's Quit). `settings`: `settings.toml`'s
/// `[gui]` (the scale, the tips seen, the default styles for new actions, the tray, the live output window's place).
///
/// **The app lives in the tray, the window is a view into it** (DESIGN.md "Views and navigation" point 4): with the
/// tray on, the dot has a thread of its own ([`crate::tray::Dot`]); going to the tray closes the window (its GPU
/// memory freed) and this thread waits in the tray ([`in_tray`]) until the dot asks for a window or a serious
/// notice opens one behind the game. Started in the tray, no window is made at all. The notifications are kept
/// from one window to the next.
///
/// A window that crashes stops nothing but itself: the crash file is written (the panic hook), the engine stays as
/// it was, and a new window opens on home with a notice, within [`WindowCrashes`]' limit. eframe runs winit's event
/// loop again for each window (its `run_and_return`), each with a new GPU device.
/// `crash_file`: the crash file the panic hook just wrote, marked as restarted (the app's), for the notice's link.
pub fn open(
    gui: GuiSide,
    settings: sidestick_core::config::GuiSettings,
    start_in_tray: bool,
    crash_file: impl Fn() -> Option<String>,
) -> Result<Ended, String> {
    use crate::tray_rule::WindowCrashes;
    let gui = Rc::new(gui);
    // The dot, always (Off too): the quit question's Go to the tray works whatever `[gui] tray`
    // says (DESIGN.md "Quitting"), and its thread watches for Windows shutting down (EDGE_CASES E5). Never in the
    // tray without it: it's the only way back.
    let dot = match crate::tray::Dot::start(gui.dot_handle(), gui.commands.clone()) {
        Ok(dot) => Some(Rc::new(dot)),
        Err(e) => {
            crate::eprint_safe!("no tray icon ({e}): the window stays open");
            None
        }
    };
    let mut kept = Kept::new(TrayRule::new(settings.tray, start_in_tray));
    let mut crashes = WindowCrashes::default();
    let mut fails = crate::tray_rule::OpenFailures::default();
    // After a crash: the crash file, if it was written.
    let mut crashed: Option<Option<String>> = None;
    // The next window, `None`: in the tray first.
    let mut next = match &dot {
        Some(_) if start_in_tray => None,
        _ => Some(How::Front),
    };
    // A window has opened once: a later one that can't open (a GPU reset) counts as a crash, not as a failed launch
    // that ends the app mid-game. Started in the tray, the first window is such a later one too.
    let mut opened = next.is_none();
    loop {
        let how = match (next, &dot) {
            (Some(how), _) => how,
            (None, Some(dot)) => {
                match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    in_tray(&gui, dot, &mut kept)
                })) {
                    Ok(Some(how)) => how,
                    Ok(None) => return Ok(Ended::Quit),
                    // A crash while in the tray: as a window's, a window opens behind the game.
                    Err(_) => {
                        if !crashes.reopen(Instant::now()) {
                            return Ok(give_up(&gui));
                        }
                        kept = Kept::new(TrayRule::after_crash(
                            settings.tray,
                            start_in_tray,
                            gui.state().0,
                        ));
                        crashed = Some(crash_file());
                        gui.say(sidestick_core::notice::Notice::WindowCrashed {
                            file: crashed.clone().flatten(),
                        });
                        How::Behind
                    }
                }
            }
            (None, None) => How::Front,
        };
        let started = Instant::now();
        let mut quick_wait = None;
        let handover = Rc::new(RefCell::new(Handover::default()));
        let this = std::mem::replace(&mut kept, Kept::new(TrayRule::new(false, false)));
        let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            one_window(
                Rc::clone(&gui),
                settings.clone(),
                how,
                // Kept until a window opens: one that won't open still has it to say.
                crashed.clone(),
                this,
                dot.clone(),
                Rc::clone(&handover),
            )
        }));
        gui.forget_window();
        crate::single::set_window(None);
        crate::tray::forget_handle();
        if let Some(dot) = &dot {
            dot.set_window(None);
        }
        match shown {
            Ok(Err(e)) if !opened => return Err(e),
            // A window that won't open after the first one (a GPU driver reset): not a crash, tried
            // again after a wait (3 s, 6 s, 15 s), the engine running on meanwhile and the dot still answering.
            Ok(Err(e)) => {
                let Some(wait) = fails.failed() else {
                    return Ok(give_up_open(&gui, &e));
                };
                crate::eprint_safe!(
                    "a window couldn't open ({e}): tried again in {} s",
                    wait.as_secs()
                );
                gui.window_gone();
                kept = Kept::new(TrayRule::after_crash(
                    settings.tray,
                    start_in_tray,
                    gui.state().0,
                ));
                // Said once, by the window that opens in the end (no crash file of its own; a crash just before
                // keeps its own).
                if fails.first() && crashed.is_none() {
                    crashed = Some(None);
                    gui.say(sidestick_core::notice::Notice::WindowCrashed { file: None });
                }
                if let Some(dot) = &dot {
                    dot.set_crashed(true);
                }
                next = match wait_answering(&gui, dot.as_deref(), Instant::now() + wait) {
                    Waited::Quit => return Ok(Ended::Quit),
                    Waited::Front => Some(How::Front),
                    Waited::Over => Some(How::Behind),
                };
                continue;
            }
            Ok(Ok(())) => {
                opened = true;
                fails.opened();
                crashed = None;
                let back = handover.take();
                if let Some(k) = back.kept {
                    kept = k;
                }
                // Closed to the tray: what it had open in the controller closes with it; the app runs on.
                if back.to_tray && dot.is_some() {
                    gui.window_gone();
                    next = None;
                    continue;
                }
                return Ok(if back.quit {
                    Ended::Quit
                } else {
                    Ended::Closed
                });
            }
            Err(_) => {
                opened = true;
                // Crashed in its first seconds (a GPU reset): the next one waits as a window that won't open does.
                if started.elapsed() < crate::tray_rule::QUICK_CRASH {
                    quick_wait = fails
                        .failed()
                        .or(crate::tray_rule::OPEN_WAITS.last().copied());
                } else {
                    fails.opened();
                }
            }
        }
        if !crashes.reopen(Instant::now()) {
            return Ok(give_up(&gui));
        }
        crate::eprint_safe!(
            "the window crashed ({} in the last 10 minutes): a new one opens, the app stays as it was",
            crashes.recent()
        );
        gui.window_gone();
        crashed = Some(crash_file());
        // In game, a sound too: softer than a red flag, the controls still work.
        gui.say(sidestick_core::notice::Notice::WindowCrashed {
            file: crashed.clone().flatten(),
        });
        // What the crashed window had is lost (DESIGN.md point 4, "Checked"); the tray's rule follows the state as it
        // is now, so a window reopened while On doesn't go back to the tray at once.
        kept = Kept::new(TrayRule::after_crash(
            settings.tray,
            start_in_tray,
            gui.state().0,
        ));
        // A new window shows, whatever the start was: behind the game, never focused (DESIGN.md "Silent open
        // behind the game"), and not while a game runs in exclusive fullscreen (the engine runs on meanwhile, the
        // dot says the crash and still answers).
        if let Some(dot) = &dot {
            dot.set_crashed(true);
        }
        next = match wait_answering(
            &gui,
            dot.as_deref(),
            Instant::now() + quick_wait.unwrap_or_default(),
        ) {
            Waited::Quit => return Ok(Ended::Quit),
            Waited::Front => Some(How::Front),
            Waited::Over => Some(How::Behind),
        };
    }
}

/// How a wait before a new window ended.
enum Waited {
    /// Its time is up and no game is in exclusive fullscreen: the window opens behind the game.
    Over,
    /// The dot's Open or Switch off: the window opens in front now.
    Front,
    /// The dot's Quit.
    Quit,
}

/// Waits until `until`, then as long as a game runs in exclusive fullscreen, the engine running on meanwhile; the
/// dot's menu still answers (Open and Switch off end the wait, Quit ends the app).
fn wait_answering(gui: &GuiSide, dot: Option<&crate::tray::Dot>, until: Instant) -> Waited {
    use crate::tray::Ask;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() && !crate::tray::exclusive_fullscreen() {
            return Waited::Over;
        }
        let tick = if left.is_zero() {
            Duration::from_secs(1)
        } else {
            left.min(Duration::from_secs(1))
        };
        let Some(dot) = dot else {
            std::thread::sleep(tick);
            continue;
        };
        // Reading the thread's messages meanwhile: winit's windows live on it (EDGE_CASES E5).
        match crate::shutdown::recv_answering(&dot.asks, tick) {
            Ok(Ask::Quit) => return Waited::Quit,
            Ok(Ask::SwitchOff) => {
                gui.send(Command::SwitchOff);
                return Waited::Front;
            }
            Ok(Ask::Open) => return Waited::Front,
            Err(_) => {}
        }
    }
}

/// Too many window crashes: the app stops, the way a closed window stops it: the GUI side goes, the controller
/// switches off (vJoy back to neutral, the LEDs back) and the app ends with this error, not by the panic racing that.
/// The engine says it first, with its sound in game.
fn give_up(gui: &GuiSide) -> Ended {
    let why = format!(
        "the window crashed {} times within {} minutes: stopped, to be safe (see the crash files)",
        crate::tray_rule::REOPENS + 1,
        crate::tray_rule::CRASHES_WITHIN.as_secs() / 60
    );
    gui.say(sidestick_core::notice::Notice::RunStopped {
        cause: StopCause::WindowCrashes,
        detail: why.clone(),
    });
    Ended::GaveUp {
        cause: StopCause::WindowCrashes,
        why,
    }
}

/// A window that won't open, still after the last wait (`e`: why, the last time): the app stops as [`give_up`] does.
fn give_up_open(gui: &GuiSide, e: &str) -> Ended {
    let waits: u64 = crate::tray_rule::OPEN_WAITS
        .iter()
        .map(Duration::as_secs)
        .sum();
    let why = format!(
        "a new window couldn't open, tried {} times over {waits} s ({e}): stopped, to be safe",
        crate::tray_rule::OPEN_WAITS.len() + 1
    );
    gui.say(sidestick_core::notice::Notice::RunStopped {
        cause: StopCause::WindowWontOpen,
        detail: why.clone(),
    });
    Ended::GaveUp {
        cause: StopCause::WindowWontOpen,
        why,
    }
}

/// How a new window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// In front, focused (the launch, the dot's Open).
    Front,
    /// Behind every window, never focused (after a crash, or a serious notice while in the tray: DESIGN.md
    /// "Silent open behind the game"): put at the bottom while still hidden, then shown by eframe not activated
    /// (winit's first show is then `SW_SHOWNOACTIVATE`).
    Behind,
}

/// What lives on from one window to the next (closed to the tray, then opened again): the notifications and what
/// watches them, the tray's rule. Lost with a window that crashed.
struct Kept {
    notifications: Notifications,
    silent_open: crate::tray_rule::SilentOpen,
    tray_rule: TrayRule,
    /// The notifications' clock (their toasts' times), the same for every window.
    clock: Instant,
    /// Where the last window was, so the next one opens there (as the hidden window did).
    place: Option<Place>,
}

/// A window's place, in egui's points before the zoom (what a `ViewportBuilder` takes): its outer corner, its inner
/// size, maximized. The size and corner are the last ones while not maximized.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    corner: egui::Pos2,
    size: egui::Vec2,
    maximized: bool,
}

impl Kept {
    fn new(tray_rule: TrayRule) -> Self {
        Self {
            notifications: Notifications::default(),
            silent_open: Default::default(),
            tray_rule,
            clock: Instant::now(),
            place: None,
        }
    }
}

/// What a closed window hands back (from eframe's `on_exit`).
#[derive(Default)]
struct Handover {
    kept: Option<Kept>,
    /// It closed to go to the tray (else: the app ends).
    to_tray: bool,
    /// It closed for the dot's Quit (else: its ✕), for the end line.
    quit: bool,
}

/// In the tray, no window (DESIGN.md "The app lives in the tray"): the dot runs on its own thread; this thread
/// takes the notices (kept for the next window), lets go of held inputs and waits for a reason to open a window: the
/// dot's Open or Switch off (in front), switching on at the start that can't go ahead by itself (in front, its
/// reasons shown), an orange or red notice while On or the engine stopping by itself (behind the game, once
/// exclusive fullscreen is over). `None`: the dot's Quit.
fn in_tray(gui: &GuiSide, dot: &crate::tray::Dot, kept: &mut Kept) -> Option<How> {
    use crate::tray::Ask;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::RecvTimeoutError;
    let stopped = Arc::new(AtomicBool::new(false));
    let s = Arc::clone(&stopped);
    gui.when_off(move || s.store(true, Ordering::Relaxed));
    let leave = loop {
        match crate::shutdown::recv_answering(&dot.asks, Duration::from_secs(1)) {
            Ok(Ask::Open) => break Some(How::Front),
            Ok(Ask::SwitchOff) => {
                gui.send(Command::SwitchOff);
                break Some(How::Front);
            }
            Ok(Ask::Quit) => break None,
            Err(RecvTimeoutError::Timeout) => {}
            // The dot is gone: never in the tray without it.
            Err(RecvTimeoutError::Disconnected) => break Some(How::Front),
        }
        // A second launch of the app: this one's window, in front (EDGE_CASES E4).
        if crate::single::asked() {
            break Some(How::Front);
        }
        // In the tray the inputs let go by themselves (DESIGN.md "Hold inputs" (2): never forgotten).
        if gui.held() {
            gui.hold(false);
        }
        // Started in the tray, before the first scan: nothing to decide yet.
        if !gui.home_ready() {
            continue;
        }
        // Started in the tray, no window fills: the launch ends with the first scan.
        crate::launch::done("in the tray, the first scan done");
        let (state, _) = gui.state();
        let (view, home) = (gui.view(), gui.home());
        let now = kept.clock.elapsed();
        take_notices(
            gui,
            &crate::i18n::current(),
            &mut kept.notifications,
            now,
            &view,
            &home,
        );
        let _ = kept.tray_rule.hide_now(state);
        let waits = home.verdict.as_ref().is_some_and(|v| !v.allows(false));
        if kept.tray_rule.show_now(state, waits) {
            break Some(How::Front);
        }
        if stopped.swap(false, Ordering::Relaxed) {
            kept.silent_open.stopped();
        }
        let running = crate::tray_rule::running(state);
        let exclusive = crate::tray::exclusive_fullscreen();
        let serious = kept.notifications.serious();
        if kept.silent_open.open_now(serious, true, running, exclusive) {
            break Some(How::Behind);
        }
    };
    gui.forget_window();
    leave
}

/// The notices that came since the last look, worded, with the local time. `true`: an edit was refused among them.
fn take_notices(
    gui: &GuiSide,
    words: &Words,
    notifications: &mut Notifications,
    now: Duration,
    view: &EngineView,
    home: &HomeView,
) -> (bool, Option<StopCause>) {
    // Home knows every bound device; the engine's view the ones it runs.
    let label = |id: DeviceId| {
        home.cards
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.label.clone())
            .or_else(|| {
                view.devices
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| d.label.clone())
            })
            .unwrap_or_else(|| id.to_string())
    };
    let mut refused = false;
    let mut stopped = None;
    let fresh: Vec<_> = gui.notices.try_iter().collect();
    for timed in fresh {
        refused |= matches!(
            timed.notice,
            sidestick_core::notice::Notice::EditRefused { .. }
        );
        // `run` switched off by itself (not the window's own give-up: the app ends then).
        if let sidestick_core::notice::Notice::RunStopped { cause, .. } = &timed.notice
            && !matches!(cause, StopCause::WindowCrashes | StopCause::WindowWontOpen)
        {
            stopped = Some(*cause);
        }
        let worded = word(words, &timed.notice, &label);
        notifications.push(timed.notice, worded, local_clock(), now);
    }
    (refused, stopped)
}

/// One window, until it's closed (or panics). `crashed`: the one before it crashed (with its crash file), said by a
/// notice.
fn one_window(
    gui: Rc<GuiSide>,
    settings: sidestick_core::config::GuiSettings,
    how: How,
    crashed: Option<Option<String>>,
    kept: Kept,
    dot: Option<Rc<crate::tray::Dot>>,
    handover: Rc<RefCell<Handover>>,
) -> Result<(), String> {
    let sidestick_core::config::GuiSettings {
        scale,
        tips_seen,
        new_actions,
        live_window,
        main_window,
        drawing,
        gpu_priority,
        last_version_seen,
        hold_key,
        ..
    } = settings;
    let language = crate::i18n::language();
    let words = (*language.words()).clone();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(words.get("app.name", &[]))
        .with_inner_size([1200.0, 760.0])
        .with_min_inner_size([720.0, 460.0])
        // Our own title bar (DESIGN.md "Our own title bar"): no Windows frame.
        .with_decorations(false)
        // Behind the game: eframe shows the window after its first frame; not activated, it doesn't take the
        // focus from the game (winit's first show is then `SW_SHOWNOACTIVATE`).
        .with_active(how == How::Front);
    // Back from the tray: where the last one was; the first window: where the last launch's closed (`[gui]
    // main_window`, dropped by the app if its monitor is gone), else centered on the main monitor.
    let mut kept = kept;
    if kept.place.is_none() {
        kept.place = main_window.map(|p| Place {
            corner: egui::pos2(p.x as f32, p.y as f32),
            size: egui::vec2(p.width as f32, p.height as f32),
            maximized: p.maximized,
        });
    }
    let centered = kept.place.is_none();
    if let Some(place) = kept.place {
        viewport = viewport
            .with_position(place.corner)
            .with_inner_size(place.size)
            // Behind the game, never maximized: Windows has no maximize-without-activating, so winit's
            // `SW_MAXIMIZE` at the first show would bring it on top of the game. It opens at its last restored size
            // and maximizes once the user brings it forward (`follow_place`).
            .with_maximized(place.maximized && how == How::Front);
    }
    let mut options = eframe::NativeOptions {
        viewport,
        centered,
        ..Default::default()
    };
    match drawing {
        sidestick_core::config::Drawing::Gpu => options.wgpu_options.wgpu_setup = gpu_drawing(),
        sidestick_core::config::Drawing::Dx12 => options.wgpu_options.wgpu_setup = dx12_drawing(),
        sidestick_core::config::Drawing::Cpu => options.wgpu_options.wgpu_setup = cpu_drawing(),
    }
    crate::launch::mark("opening the window");
    eframe::run_native(
        "SideStick",
        options,
        Box::new(move |cc| {
            crate::launch::mark("window and GPU ready");
            let fonts_found = load_fonts(&cc.egui_ctx);
            crate::launch::mark("fonts loaded");
            // How it draws, for the session log (the lag behind the game).
            if let Some(state) = cc.wgpu_render_state.as_ref() {
                let info = state.adapter.get_info();
                gui.watch().set_drawing(format!(
                    "drawing: {} ({:?}, {:?}), asked: {drawing:?}",
                    info.name, info.backend, info.device_type
                ));
                // The GPU crash: egui only says "Failed to create staging buffer" when wgpu's device is lost;
                // wgpu's own reason, in the session log before the crash's line.
                state.device.set_device_lost_callback(|reason, message| {
                    crate::log(&format!(
                        "drawing: the GPU device was lost ({reason:?}): {message}"
                    ));
                });
            }
            // Press to find wakes the window up at once, instead of at its next look. The main window by its ID: from
            // the engine's thread, a plain `request_repaint` wakes whichever window is drawing at that moment, the
            // live output's sometimes.
            // A 1 ms delay, not none: egui draws twice for each request with no delay ("to give some things time to
            // settle"), once for one with a delay; one frame per hand-over is what the true 60 fps needs.
            // While the window is dragged by our own title bar, the wakes draw nothing: the
            // picture catches up at the first wake after the button goes up.
            let bar = crate::title_bar::TitleBar::default();
            let moving = bar.moving();
            let (ctx, still) = (cc.egui_ctx.clone(), moving.clone());
            gui.set_waker(move || {
                if !crate::title_bar::still_moving(&still) {
                    ctx.request_repaint_after_for(WAKE_DELAY, egui::ViewportId::ROOT)
                }
            });
            // The live output window's: the main window too, since the live output is an immediate viewport drawn
            // inside its frame (egui sends a repaint of it to its parent anyway). Both wakes of one engine tick then
            // make one frame: the second asks for no sooner than the first, egui keeps one.
            let ctx = cc.egui_ctx.clone();
            gui.set_live_waker(move || {
                if !crate::title_bar::still_moving(&moving) {
                    ctx.request_repaint_after_for(WAKE_DELAY, egui::ViewportId::ROOT)
                }
            });
            // The window's own handle: the live output window is its owned window, a window behind the game is put
            // under every window, the game's too, before it shows.
            crate::tray::keep_handle(cc);
            if how == How::Behind {
                crate::tray::to_bottom();
            }
            // A second launch wakes this window, which comes to the front (`logic`).
            crate::single::set_window(Some(cc.egui_ctx.clone()));
            // The dot's menu wakes this window, which answers it (`follow_tray`); no crash to say any more.
            if let Some(dot) = &dot {
                dot.set_window(Some(cc.egui_ctx.clone()));
                dot.set_crashed(false);
            }
            let Kept {
                notifications,
                silent_open,
                tray_rule,
                clock,
                place,
            } = kept;
            theme::apply(&cc.egui_ctx, &DARK);
            let zoom = f32::from(scale) / 100.0;
            cc.egui_ctx.set_zoom_factor(zoom);
            let mut window = Window {
                catalogue: None,
                catalogue_asks: 0,
                gui,
                worded: RefCell::new(None),
                games_live: RefCell::new(None),
                words,
                language,
                notifications,
                clock,
                maximize_when_focused: how == How::Behind && place.is_some_and(|p| p.maximized),
                place,
                opened_at: place,
                column_open: false,
                homeui: {
                    let mut homeui = HomeUi::default();
                    homeui.live = crate::live::LiveUi::remembering(
                        live_window,
                        crate::title_bar::TitleBar::for_live(
                            &bar,
                            &cc.egui_ctx,
                            crate::live::viewport_id(),
                        ),
                    );
                    homeui
                },
                deviceui: DeviceUi::with_styles(new_actions),
                modesui: Default::default(),
                gamestatesui: Default::default(),
                ledui: Default::default(),
                setupui: Default::default(),
                setup_turn: Default::default(),
                opening: crate::opening_ui::OpeningUi::at_launch(last_version_seen.as_deref()),
                signals: Default::default(),
                doctor: Default::default(),
                stacks: Default::default(),
                share: Default::default(),
                tell_apart: Default::default(),
                which_device: Default::default(),
                import_ties: Default::default(),
                report: Default::default(),
                screen: Screen::Home,
                opened: Instant::now(),
                zoom,
                fonts_found,
                tips: Tips::new(&tips_seen),
                tip_for_good: true,
                walk: tutorial::Walk::default(),
                first_run_marked: false,
                waiter: Default::default(),
                open_tip: None,
                shaded: false,
                on_screen: Default::default(),
                finding: (false, false),
                views: false,
                focused: true,
                tray_rule,
                silent_open,
                dot,
                handover,
                gpu: crate::gpu_priority::GpuPriority::new(gpu_priority),
                closing: Default::default(),
                title_bar: bar,
                overlay: Default::default(),
                choices: crate::settings_ui::Choices::new(drawing, gpu_priority, hold_key),
            };
            // The window before this one crashed: said at once, an orange toast (the app stayed as it was).
            if let Some(file) = crashed {
                let notice = sidestick_core::notice::Notice::WindowCrashed { file };
                let words = word(&window.words, &notice, &|id: DeviceId| id.to_string());
                window
                    .notifications
                    .push(notice, words, local_clock(), window.clock.elapsed());
            }
            #[cfg(debug_assertions)]
            toast_burst(&mut window);
            Ok(Box::new(window))
        }),
    )
    .map_err(|e| e.to_string())
}

/// Trying the toast stack (COMMANDS.md; dev builds only): `SIDESTICK_TOASTS=8` raises that many toasts as the window
/// opens: "Test device N offline" (a wait) and "back" (timed) in turn, the second one red (it stays until clicked).
#[cfg(debug_assertions)]
fn toast_burst(window: &mut Window) {
    use sidestick_core::notice::Notice;
    let Some(n) = (std::env::var("SIDESTICK_TOASTS").ok()).and_then(|v| v.parse::<u128>().ok())
    else {
        return;
    };
    let name = |id: DeviceId| format!("Test device {}", id.0.as_u128());
    for k in 1..=n {
        let notice = match k {
            2 => Notice::RunStopped {
                cause: StopCause::VJoyWrite,
                detail: "SIDESTICK_TOASTS".into(),
            },
            // Every other one timed (a device back), the rest waits (offline): both clocks to try.
            k if k % 2 == 0 => Notice::DeviceOnline {
                device: DeviceId(uuid::Uuid::from_u128(k)),
                away: Some(Duration::from_millis(1200)),
            },
            _ => Notice::DeviceOffline {
                device: DeviceId(uuid::Uuid::from_u128(k)),
                grace: Duration::from_secs(9),
            },
        };
        let words = word(&window.words, &notice, &name);
        let now = window.clock.elapsed();
        window.notifications.push(notice, words, local_clock(), now);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Device,
}

/// The device view built, the language it was worded in, the view shown.
type Worded = (Arc<DeviceView>, crate::i18n::Language, Arc<DeviceView>);
/// The live inputs sent, the view they were put on, the inputs shown.
type GamesLive = (Arc<LiveInputs>, Arc<DeviceView>, Arc<LiveInputs>);

struct Window {
    gui: Rc<GuiSide>,
    /// The controls catalogue, while it's open, and its clicks counted (their answers come back by number).
    catalogue: Option<crate::catalogue::Window>,
    catalogue_asks: u32,
    /// The device view as the controller built it, then as shown: its add-ons' own names worded, in this language
    /// ([`Window::device_view`]).
    worded: RefCell<Option<Worded>>,
    /// The live inputs as the engine sent them, then with the add-ons' values on the view's lines
    /// ([`Window::live_inputs`]).
    games_live: RefCell<Option<GamesLive>>,
    words: Words,
    /// The language `words` are in: a new pick swaps them ([`crate::i18n::set_language`]).
    language: crate::i18n::Language,
    notifications: Notifications,
    /// The notifications' clock, kept from one window to the next.
    clock: Instant,
    /// Where this window is, for the next one (back from the tray) and the next launch (`[gui] main_window`).
    place: Option<Place>,
    /// Where it opened: its place is saved as it closes only when it moved since.
    opened_at: Option<Place>,
    /// Opened behind the game restored while the last one was maximized: maximized again when it first gets
    /// the focus, and its place kept as it was until then.
    maximize_when_focused: bool,
    column_open: bool,
    homeui: HomeUi,
    deviceui: DeviceUi,
    modesui: crate::modes::ModesUi,
    /// The Game states editor, over the actions page (IDEAS.md "The game state layer", point 6).
    gamestatesui: crate::game_states_ui::GameStatesUi,
    ledui: crate::led_editor::LedUi,
    /// One device's setup (DESIGN.md "The doctor" point 9, step 4), floating over home.
    setupui: crate::device_setup::SetupUi,
    /// The doctor's "Need setup · Setup": several devices' setup in turn.
    setup_turn: crate::setup_flow::SetupTurn,
    /// The opening words (DESIGN.md "The doctor" point 9, step 4, the onboarding): by themselves at the launch (before
    /// anything else), or from the title bar's version.
    opening: Option<crate::opening_ui::OpeningUi>,
    /// The app signals (DESIGN.md "The LED canvas", point 17), over any view.
    signals: crate::signals_ui::SignalsUi,
    /// The doctor's window (DESIGN.md "The doctor", point 5).
    doctor: crate::doctor_window::DoctorUi,
    /// Each side's toasts as last drawn ([`LEFT`], then the right).
    stacks: [StackAs; 2],
    /// The unknown LED model's share: its toast and dialog.
    share: crate::led_share::ShareUi,
    /// "Tell them apart" (DESIGN.md "Identical devices", point 1): its picks while it's open.
    tell_apart: crate::tell_apart::TellApartUi,
    which_device: crate::which_device::WhichDeviceUi,
    /// An import's ties (DESIGN.md "Files, storage and import / export"): what each card was said to be.
    import_ties: crate::import_ties::ImportTiesUi,
    /// The report's dialog: from the doctor's foot, the crash's card or the header's "Report a problem".
    report: crate::led_share::ReportUi,
    /// Home or the device view: the GUI opens on home, and stays where the user goes (DESIGN.md "Views and
    /// navigation", point 2).
    screen: Screen,
    opened: Instant,
    /// The zoom last saved, to see Ctrl + / Ctrl - change it.
    zoom: f32,
    fonts_found: bool,
    tips: Tips,
    /// The open tip's "Don't show this again", ticked by default.
    tip_for_good: bool,
    /// The open editor's guided walk, its step (DESIGN.md "Each editor's help").
    walk: tutorial::Walk,
    /// First run's profile pre-mapped: the mark asked for (once).
    first_run_marked: bool,
    /// The launch's waiter (DESIGN.md "GUI", "Loading at launch").
    waiter: crate::waiter_ui::WaiterUi,
    /// The tip open in the Tutorials tab.
    open_tip: Option<&'static str>,
    /// A tutorial's tip shades the window (as of the last frame).
    shaded: bool,
    /// The tips whose thing was on screen last frame ("Show me in context").
    on_screen: std::collections::BTreeSet<&'static str>,
    /// Press to find asked of the controller, and whether On (sent on change only).
    finding: (bool, bool),
    /// The device view in front, as told to the controller (the live views; sent on change only).
    views: bool,
    /// The window had the focus last frame: getting it back tells the controller (the doctor looks again: a
    /// program started meanwhile, DESIGN.md "The doctor", point 4).
    focused: bool,
    /// When the window goes to the tray (`[gui] tray`).
    tray_rule: TrayRule,
    /// Kept in step with the notices shown here, so only the ones that come in the tray open a window behind the game.
    silent_open: crate::tray_rule::SilentOpen,
    /// The tray dot, on its own thread (either tray setting): its menu's asks come here while this window is open.
    dot: Option<Rc<crate::tray::Dot>>,
    /// What this window hands back when it closes (to the tray, or the app ends).
    handover: Rc<RefCell<Handover>>,
    /// Our GPU priority, high while one of our windows has the focus.
    gpu: crate::gpu_priority::GpuPriority,
    /// The quit question (DESIGN.md "Quitting"): showing, and whether the next close is the app's own.
    closing: crate::quit_rule::Closing,
    /// Our own title bar (DESIGN.md "Our own title bar").
    title_bar: crate::title_bar::TitleBar,
    /// The big overlay of our own title bar: Settings or Tutorials, none when closed.
    overlay: crate::settings_ui::Overlay,
    /// The Settings overlay's own choices (drawing, the GPU priority, Hold inputs' combination).
    choices: crate::settings_ui::Choices,
}

impl eframe::App for Window {
    /// A press Windows took for a move or a resize by our own title bar is let go before egui sees the frame's input.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.title_bar.input(ctx, raw);
    }

    /// Closing the app with the live output window open: its place is saved as if it closed first.
    fn on_exit(&mut self) {
        self.homeui.live.save(&self.gui);
        // The device view's "+ Add…" form closes with the window too (to the tray while On, say): the next window gets
        // a fresh `DeviceUi`, so its name would stay watched by the add-on.
        let mut out = Vec::new();
        let on = self.gui.state().0 == EngineState::On;
        self.deviceui.left(on, &mut out);
        for c in out {
            self.gui.send(c);
        }
        // The main window's place for the next launch, when it moved since it opened.
        if let Some(p) = self.place
            && self.place != self.opened_at
        {
            self.gui
                .send(Command::MainWindow(sidestick_core::config::WindowPlace {
                    x: p.corner.x.round() as i32,
                    y: p.corner.y.round() as i32,
                    width: p.size.x.round().max(0.0) as u32,
                    height: p.size.y.round().max(0.0) as u32,
                    maximized: p.maximized,
                }));
        }
        // What lives on in the tray and in the next window: the notifications, the tray's rule. In the tray no toast is
        // seen: the next window's first look charges nothing.
        self.notifications.unseen();
        let kept = Kept {
            notifications: std::mem::take(&mut self.notifications),
            silent_open: self.silent_open,
            tray_rule: self.tray_rule,
            clock: self.clock,
            place: self.place,
        };
        self.handover.borrow_mut().kept = Some(kept);
    }

    /// Before each frame (minimized too): a second launch's ask, the dot's asks, going to the tray, the window's ✕.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let focused = ctx.input(|i| i.focused);
        if focused && !self.focused {
            self.gui.send(Command::FocusBack);
        }
        self.focused = focused;
        // A language picked (the opening words, the footer): every text follows from this frame on, no restart; the
        // controller saves it. Notices already in the bell keep the words they came with.
        let language = crate::i18n::language();
        if language != self.language {
            self.language = language;
            self.words = (*language.words()).clone();
            self.gui.send(Command::Language(language));
            ctx.request_repaint();
        }
        if crate::single::asked() {
            crate::tray::to_front(ctx);
        }
        // Its place, for the tray's next window and the next launch.
        self.follow_place(ctx);
        if self.dot.is_some() {
            self.follow_tray(ctx);
        }
        // A restore or an update handed to a second process: the app ends, as Quit does, and opens again once it's done. Here and
        // not in `ui`, which a minimized window never runs: that process would wait for us in vain.
        if self.gui.home().restarting {
            self.handover.borrow_mut().quit = true;
            self.closing.ours();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.follow_close(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The frame trace (SIDESTICK_FRAME_TRACE): this frame timed until the end of this function.
        let trace = std::sync::Arc::clone(&self.gui.watch().trace);
        let _frame_timed = trace.frame(crate::frame_trace::Window::Main);
        if trace.is_on() {
            trace.causes(crate::frame_trace::Window::Main, cause_names(ui.ctx()));
        }
        // Testing the reopen (COMMANDS.md): `SIDESTICK_GUI_PANIC=<seconds>` crashes every window that long after it
        // opened, as `run --panic-thread` does for a helper thread.
        if test_panic_after().is_some_and(|after| self.opened.elapsed() >= after) {
            panic!("test panic in the window (SIDESTICK_GUI_PANIC)");
        }
        if let Some(after) = test_panic_after() {
            ui.ctx()
                .request_repaint_after(after.saturating_sub(self.opened.elapsed()));
        }
        // The watchers: how late this frame starts, and our GPU priority following the focus (the
        // main window or the live output).
        let focused = ui.ctx().input(|i| i.focused) || self.homeui.live.focus().0;
        self.gui.watch().drawn(focused);
        if let Some(line) = self.gpu.follow(focused) {
            self.gui.watch().set_priority(line);
        }
        // Over everything, the loading screen too (switched on at the launch, `gui --on`).
        self.quit_question(ui.ctx());
        crate::launch::once("the first frame drawn");
        // Our own title bar, on every screen of the window, above everything (DESIGN.md "Our own title bar"); the cog,
        // "?" and the bug once home is shown.
        let full = self.waiter.over() && !self.opening.as_ref().is_some_and(|o| o.by_itself());
        let update = self.gui.home().app_update.clone();
        let pill = (update.out.as_deref()).filter(|_| !update.skipped);
        let strip = crate::title_bar::show(
            ui,
            &self.words,
            &mut self.title_bar,
            crate::title_bar::Kind::Main { full },
            self.gui.brightness(),
            pill.map(|n| n.version.as_str()),
        );
        if let Some(level) = strip.brightness {
            self.gui.send(Command::Brightness(level));
        }
        // The opening words, before anything else (the launch's scan goes on behind them): the whole window.
        if let Some(o) = &mut self.opening
            && o.by_itself()
        {
            // "The guide" there too: the first thing a new user sees.
            o.guide = self.gui.home().guide;
            let done = crate::opening_ui::full(ui, &self.words, o);
            if std::mem::take(&mut o.open_guide) {
                self.gui.send(Command::OpenGuide(None));
            }
            if done {
                self.gui
                    .send(Command::OpeningSeen(crate::opening::version()));
                self.opening = None;
                // The scan went on behind them: the waiter replays the launch.
                self.waiter.replay(self.opened.elapsed());
            }
            return;
        }
        // The launch's waiter until all its rows landed and the hold is over, never a half-filled GUI (DESIGN.md "GUI",
        // "Loading at launch").
        if !self.waiter.over() {
            let launch = self.gui.launch();
            let home = self.gui.home();
            let ready = self.gui.home_ready();
            match self.waiter.show(
                ui,
                &self.words,
                &launch,
                &home,
                ready,
                self.opened.elapsed(),
            ) {
                None => return,
                // Home from the next frame: the click or the key that ended the waiter never reaches it (Escape would
                // close the doctor just opened).
                Some(ended) => {
                    self.after_waiter(ended, &home);
                    ui.ctx().request_repaint();
                    return;
                }
            }
        }
        // Its last moments, fading out while home fades in under it (nothing once faded).
        self.waiter
            .fade(ui.ctx(), &self.words, &self.gui.launch(), &self.gui.home());
        let fading_in = self.waiter.home_opacity(ui.ctx());
        if fading_in < 1.0 {
            ui.multiply_opacity(fading_in);
        }
        crate::launch::done("the GUI filled");
        let (state, why) = self.gui.state();
        let view = self.gui.view();
        let home = self.gui.home();
        self.take_notices(&view, &home);
        // Starting or On: a Switch on begun clears the old stop, so its failure says its own words. Not Stopping: a stop's own switch off mustn't clear it.
        self.doctor
            .live
            .follow(matches!(state, EngineState::Starting | EngineState::On));
        // Stopped by itself: its cause in the user's words, not `run`'s English (that goes to the log and a report).
        let why = match (&why, self.doctor.live.cause) {
            (Some(_), Some(cause)) => Some(crate::wording::stop_cause(&self.words, cause)),
            _ => why,
        };
        self.save_zoom(ui.ctx());

        self.homeui.anchors.clear();
        // The strip's "?" and bug (moved up from the footer); the scale tip points at its "?".
        if let Some(help) = strip.help {
            self.homeui.anchors.insert("scale", help);
        }
        match strip.click {
            // The cog and "?": the big overlay's two pages.
            Some(crate::title_bar::Click::Help) => {
                self.overlay.toggle(crate::settings_ui::Page::Tutorials)
            }
            Some(crate::title_bar::Click::Settings) => {
                self.overlay.toggle(crate::settings_ui::Page::Settings)
            }
            Some(crate::title_bar::Click::Report) => self.homeui.report_problem = true,
            Some(crate::title_bar::Click::Update) => self.choices.update.open = true,
            Some(crate::title_bar::Click::About) => {
                self.overlay.page = None;
                self.opening = Some(crate::opening_ui::OpeningUi::whats_new());
            }
            None => {}
        }
        // Keyboard shortcuts: F1 the Tutorials (help, as everywhere), F2 the Settings, F3 the app
        // signals (Ctrl+, was too near the zoom's Ctrl+ and Ctrl-). Not while typing, not under another dialog.
        if full {
            let free = !theme::was_typing(ui.ctx())
                && !self.choices.recording()
                && !theme::keys_taken(ui.ctx())
                && ui
                    .ctx()
                    .memory(|m| m.top_modal_layer())
                    .is_none_or(|top| top == crate::settings_ui::layer());
            use crate::settings_ui::Page;
            for (key, page) in [
                (egui::Key::F1, Page::Tutorials),
                (egui::Key::F2, Page::Settings),
                (egui::Key::F3, Page::Signals),
            ] {
                if free
                    && ui
                        .ctx()
                        .input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                {
                    self.overlay.toggle(page);
                }
            }
        }
        self.homeui.issues.update(&home);
        self.deviceui.anchors.clear();
        self.deviceui.clear_walks();
        let mut out: Vec<Command> = Vec::new();
        // Press to find: while one of our windows has the focus, the main one or the live output
        // (from home and the live output too); never in the background while in game (DESIGN.md
        // "Usability").
        // Off: the controller reads the devices; On: the engine reports from its own readings (App states, part 5).
        let (live_focused, live_ctrl) = self.homeui.live.focus();
        let find = matches!(state, EngineState::Off | EngineState::On)
            && (ui.ctx().input(|i| i.focused) || live_focused);
        // Ctrl + press jumps to the input, Ctrl held in either window.
        let jump = ui.input(|i| i.modifiers.ctrl) || live_ctrl;
        // Sent again when Off and On swap, so the right reader takes over (the engine stopping by itself too).
        let asked = (find, state == EngineState::On);
        if asked != self.finding {
            self.finding = asked;
            out.push(Command::Find(find));
        }
        // The live views want the axes: the device view, or "Tell them apart" (its cards' tracks).
        // And the controls catalogue: what the add-on says of a name.
        let views = matches!(self.screen, Screen::Device)
            || self.catalogue.is_some()
            || home.tell_apart.is_some()
            || home.which_device.is_some()
            || home.import_ties.is_some();
        if views != self.views {
            self.views = views;
            out.push(Command::LiveViews(views));
        }
        let active = (state != EngineState::Off)
            .then(|| view.profile.clone())
            .flatten();
        egui::Panel::top("header")
            .frame(
                Frame::new()
                    .inner_margin(Margin {
                        left: 24,
                        right: 24,
                        top: 16,
                        bottom: 28,
                    })
                    .fill(DARK.bg),
            )
            .show_separator_line(false)
            .show(ui, |ui| match self.screen {
                Screen::Home => home::header(
                    ui,
                    &self.words,
                    &home,
                    (state, why.as_deref()),
                    active.as_deref(),
                    &mut self.homeui,
                    &mut out,
                ),
                Screen::Device => {
                    match device::header(
                        ui,
                        &self.words,
                        &home,
                        (state, why.as_deref()),
                        &mut self.homeui.issues,
                        &self.homeui.live,
                        &mut self.homeui.anchors,
                        &mut out,
                    ) {
                        Some(device::Go::Home) => self.screen = Screen::Home,
                        Some(device::Go::Confirm) => self.homeui.confirm_on = true,
                        // Handled below, as home's links.
                        Some(device::Go::Place(goto)) => self.homeui.goto = Some(goto),
                        None => {}
                    }
                }
            });
        // Ctrl + click on an axis of the live output: the device view on the input driving it, the main window
        // forward.
        if let Some(place) = self.homeui.live.take_jump() {
            self.deviceui
                .find(place, &self.device_view().modes, &mut out);
            self.screen = Screen::Device;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        // A missing preset's place clicked on home: the device view, on that input. A mode's line (G11): that device
        // through the mode, its LED layer open (as the mode tree editor's "LED layer").
        match self.homeui.goto.take() {
            Some(home::Goto::Place(place)) => {
                self.deviceui
                    .show(place, &self.device_view().modes, &mut out);
                self.screen = Screen::Device;
            }
            Some(home::Goto::ModeLeds { mode, device }) => {
                let key = (self.device_view().modes.iter())
                    .find(|l| l.mode.id == mode)
                    .map(|l| l.mode.key);
                self.deviceui.open(device, &mut out);
                if let Some(key) = key {
                    self.deviceui.look_mode(key, &mut out);
                }
                self.ledui.open_layer(&mut out);
                self.screen = Screen::Device;
            }
            None => {}
        }
        // "Switch on anyway?", over either view; the view stays (On is live editing).
        home::confirm_switch_on(ui.ctx(), &self.words, &home, &mut self.homeui, &mut out);
        self.status_bar(ui, state, &view, &home);
        // The doctor's window, asked from its icon or go / no-go's setup line; never while On.
        if std::mem::take(&mut self.homeui.issues.doctor) {
            self.doctor.open(state != EngineState::Off, &mut out);
        }
        // A card's "Not hidden from games": the doctor on HidHide's line, its cards open.
        if let Some(group) = self.homeui.doctor_on.take()
            && state == EngineState::Off
        {
            self.doctor.open_on(group, &mut out);
        }
        crate::doctor_window::show(
            ui.ctx(),
            &self.words,
            &home,
            &mut self.doctor,
            state != EngineState::Off,
            &mut out,
        );
        // "Help us add it…" on the doctor's card: the share's dialog, over it.
        if let Some(usb) = self.doctor.share_led.take() {
            self.share.open(usb);
        }
        // "Tell them apart…" on the doctor's twins card: the window, over home.
        if let Some(device) = self.doctor.tell_apart.take() {
            out.push(Command::TellApart(Some(device)));
        }
        crate::tell_apart::show(
            ui.ctx(),
            &self.words,
            home.tell_apart.as_deref(),
            state,
            (self.gui.touch(), &self.gui.inputs()),
            &mut self.tell_apart,
            &mut out,
        );
        crate::which_device::show(
            ui.ctx(),
            &self.words,
            home.which_device.as_deref(),
            state,
            (self.gui.touch(), &self.gui.inputs()),
            &mut self.which_device,
            &mut out,
        );
        crate::home::forget(ui.ctx(), &self.words, home.forget.as_deref(), &mut out);
        crate::import_ties::show(
            ui.ctx(),
            &self.words,
            home.import_ties.as_deref(),
            state,
            (self.gui.touch(), &self.gui.inputs()),
            &mut self.import_ties,
            &mut out,
        );
        crate::doctor_window::restore_question(
            ui.ctx(),
            &self.words,
            home.restore_ask.as_deref(),
            &mut out,
        );
        crate::led_share::dialog(
            ui.ctx(),
            &self.words,
            home.doctor.as_deref(),
            &mut self.share,
            &mut out,
        );
        // "Send a report…" (the doctor's foot, the crash's card) or "Report a problem" (the header): one dialog,
        // over the doctor when it's open.
        if let Some(crash) = self.doctor.send_report.take() {
            self.report.open(crash, &mut out);
        }
        if std::mem::take(&mut self.homeui.report_problem) {
            self.report.open(false, &mut out);
        }
        // The big overlay (DESIGN.md "Our own title bar"): Settings, App signals or Tutorials.
        self.overlay_ui(ui.ctx(), &home, &mut out);
        // Over Settings, where its button is.
        let settings = self.overlay.page == Some(crate::settings_ui::Page::Settings);
        self.choices
            .addons
            .after(ui.ctx(), &self.words, &home.addons_list, settings, &mut out);
        let online = home.addons_list.online;
        crate::addon_ask::show(
            ui.ctx(),
            &self.words,
            home.addon_ask.as_deref(),
            online,
            &mut out,
        );
        // Over them: Settings' link and "Get SideStick…" open it.
        crate::app_update_ui::show(
            ui.ctx(),
            &self.words,
            &home.app_update,
            state != EngineState::Off,
            &mut self.choices.update,
            &mut out,
        );
        crate::led_share::report_dialog(
            ui.ctx(),
            &self.words,
            home.report.as_deref(),
            &mut self.report,
            &mut out,
        );
        // First run's "Continue" goes home, where the onboarding's tips point to "+ New", then the pre-map.
        if std::mem::take(&mut self.doctor.go_home) {
            self.screen = Screen::Home;
        }
        // First run's "Close for now" (the doctor's): the app quits, first run again at the next launch
        // (home without a working setup teaches nothing).
        if std::mem::take(&mut self.doctor.quit_app) {
            self.handover.borrow_mut().quit = true;
            self.closing.ours();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // "Make it optional…": home, that device's "Optional" tick pointed out.
        if let Some(device) = self.doctor.menu_for.take() {
            self.screen = Screen::Home;
            self.homeui.point_optional = Some((device, None));
        }
        // `[gui] tray` as saved (first run's Startup line, the tray menu): from the next switch on.
        if let Some(d) = home.doctor.as_deref() {
            self.tray_rule.set_hide_on_switch(d.startup.tray);
        }
        if self.column_open {
            self.column(ui, &mut out);
        }
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(24, 0))
                    .fill(DARK.bg),
            )
            .show(ui, |ui| {
                let off = state == EngineState::Off;
                match self.screen {
                    Screen::Home => {
                        // The device view's floating form closes with it, however the window left.
                        self.deviceui.left(state == EngineState::On, &mut out);
                        // Press to find on home: a press lights its device's card, Ctrl +
                        // press opens the device view on that input.
                        let view = self.device_view();
                        if self
                            .deviceui
                            .take_touch(&self.gui.touches(), jump, &view, &mut out)
                            && jump
                        {
                            self.screen = Screen::Device;
                            if live_focused {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                            }
                        }
                        self.homeui.lit = self.deviceui.lit_device();
                        home::body(ui, &self.words, &home, &mut self.homeui, off, &mut out);
                        // A card's click: the device view, the color trail starting there.
                        if let Some(id) = self.homeui.open.take() {
                            self.deviceui.open(id, &mut out);
                            self.screen = Screen::Device;
                        }
                    }
                    Screen::Device => {
                        let view = self.device_view();
                        home::broken_last(ui, &self.words, &home, &mut self.homeui);
                        // An edit refused or not saved says why here too, not only on home.
                        if let Some(problem) = &home.problem {
                            ui.label(RichText::new(problem).color(theme::level(Level::Orange)));
                        }
                        (self.deviceui).take_landing(self.gui.landing(), jump, &view);
                        let jumped =
                            self.deviceui
                                .take_touch(&self.gui.touches(), jump, &view, &mut out)
                                && jump;
                        if let Some(left) = self.deviceui.click_in() {
                            ui.ctx().request_repaint_after(left);
                        }
                        // Jumped from the live output window: the main window comes forward, under it.
                        if jumped && live_focused {
                            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                        }
                        self.deviceui.live = self.live_inputs(&view);
                        self.deviceui.mix = self.gui.live_handle().mix();
                        // While On only: Off, a card can carry a warning, not a running add-on's state.
                        self.deviceui.addon_states = (home.cards.iter())
                            .filter(|_| state == EngineState::On)
                            .filter_map(|c| Some((c.id, c.addon.as_ref()?.state)))
                            .collect();
                        self.deviceui.addons = (home.cards.iter())
                            .filter(|c| c.used && state == EngineState::On)
                            .filter_map(|c| {
                                crate::addon_words::crumb(
                                    &self.words,
                                    c.addon.as_ref()?,
                                    !c.optional,
                                )
                            })
                            .collect();
                        device::body(
                            ui,
                            &self.words,
                            &view,
                            !home.profiles.is_empty(),
                            state,
                            &mut self.deviceui,
                            &mut out,
                        );
                        // The mode tree's gear, the editor's only way in (no "Modes" on home): over the
                        // device view.
                        if std::mem::take(&mut self.deviceui.edit_modes) {
                            self.modesui.open();
                        }
                        if std::mem::take(&mut self.deviceui.edit_game_states) {
                            self.gamestatesui.open();
                        }
                        // Built for an older look: the controller's new one is on its way.
                        if view.asked != self.deviceui.look {
                            ui.ctx().request_repaint_after(Duration::from_millis(15));
                        }
                    }
                }
                // The mode tree editor floats over the view that opened it, as the curve editor.
                // A device's two setups (point 9, step 4: never chained), opened by a card's
                // "···" or its yellow line, floating over home: its axes' calibration, or the LED canvas on it alone.
                use crate::setup_flow::Part;
                let now = ui.ctx().input(|i| i.time);
                let open_part = |part: Part,
                                 card: &crate::model::DeviceCard,
                                 setupui: &mut crate::device_setup::SetupUi,
                                 ledui: &mut crate::led_editor::LedUi,
                                 turn: Option<(usize, usize)>,
                                 out: &mut Vec<Command>| match part
                {
                    Part::Axes => {
                        setupui.open(card, now);
                        setupui.turn = turn;
                    }
                    Part::Leds => {
                        ledui.open_single(card.id, out);
                        ledui.turn = turn;
                    }
                };
                if let Some((device, part)) = self.homeui.setup.take()
                    && let Some(card) = home.cards.iter().find(|c| c.id == device)
                {
                    self.setup_turn.clear();
                    open_part(
                        part,
                        card,
                        &mut self.setupui,
                        &mut self.ledui,
                        None,
                        &mut out,
                    );
                }
                // The doctor's "Axes to calibrate" or "LEDs to set up" (the onboarding): each device's setup in turn,
                // the next once the last one is finished (a device unbound or unplugged meanwhile is passed over); one closed without
                // finishing ends the walk. During first run the doctor comes back at the
                // end, to Continue.
                if let Some((part, asked)) = self.doctor.setups.take() {
                    self.setup_turn.start(part, asked);
                }
                if [self.setupui.closed.take(), self.ledui.closed.take()].contains(&Some(false)) {
                    self.setup_turn.stop();
                }
                if !self.setupui.is_open() && !self.ledui.is_open() && self.setup_turn.running() {
                    match self
                        .setup_turn
                        .next(|d| home.cards.iter().any(|c| c.id == d && c.state.online()))
                    {
                        Some((device, turn)) => {
                            if let Some(card) = home.cards.iter().find(|c| c.id == device) {
                                open_part(
                                    self.setup_turn.part,
                                    card,
                                    &mut self.setupui,
                                    &mut self.ledui,
                                    (turn.1 > 1).then_some(turn),
                                    &mut out,
                                );
                            }
                        }
                        None => {
                            if std::mem::take(&mut self.doctor.back_after_setups) {
                                self.doctor.open(!off, &mut out);
                            } else if !home.profiles.is_empty() {
                                // Ends on a new device's card, its ⊕ pointed out: adding it is one click.
                                // First run goes back to the doctor instead, to Continue.
                                let addable = |d| {
                                    (home.cards.iter()).any(|c| {
                                        c.id == d && !c.used && !c.not_used && c.parked.is_none()
                                    })
                                };
                                if let Some(device) = self.setup_turn.ends_on(addable) {
                                    self.homeui.point_add = Some((device, None));
                                }
                            }
                        }
                    }
                }
                // No Switch on while a setup is open (H15): the controller refuses it, whoever asks.
                self.gui
                    .set_setup_open(self.setupui.is_open() || self.ledui.is_setup_open());
                if self.setupui.is_open() {
                    crate::device_setup::show(
                        ui.ctx(),
                        &self.words,
                        &self.gui,
                        off,
                        &mut self.setupui,
                        &mut out,
                    );
                }
                // Its card says "Setup done" once the setup is closed (the LEDs': only once they're set up).
                if let Some(device) = self.setupui.applied
                    && !self.setupui.is_open()
                {
                    self.setupui.applied = None;
                    self.homeui.setup_done = Some((device, Part::Axes, None));
                }
                if let Some(device) = self.ledui.single_closed.take() {
                    self.homeui.setup_done = Some((device, Part::Leds, None));
                }
                // The mode tree editor's "LED layer": the canvas through that mode, the tree editor under
                // it (back there when the canvas closes).
                if let Some(mode) = self.modesui.led_layer.take() {
                    self.ledui.open_layer(&mut out);
                    self.deviceui.look_mode(mode, &mut out);
                }
                if let Some(mode) = self.ledui.look.take() {
                    self.deviceui.look_mode(mode, &mut out);
                }
                if self.ledui.is_open() {
                    let view = self.device_view();
                    crate::led_editor::show(
                        ui.ctx(),
                        &self.words,
                        &view,
                        home.selected.map_or("", |i| home.profiles[i].name.as_str()),
                        &mut self.ledui,
                        &mut out,
                    );
                    if std::mem::take(&mut self.ledui.go_home) {
                        self.modesui.close();
                        self.screen = Screen::Home;
                    }
                } else if self.modesui.is_open() {
                    let view = self.device_view();
                    let profile = home.selected.map_or("", |i| home.profiles[i].name.as_str());
                    crate::modes::show(
                        ui.ctx(),
                        &self.words,
                        &view,
                        profile,
                        &mut self.modesui,
                        &mut out,
                    );
                } else if self.gamestatesui.is_open() {
                    let view = self.device_view();
                    let profile = home.selected.map_or("", |i| home.profiles[i].name.as_str());
                    let live = std::sync::Arc::clone(&self.deviceui.live);
                    let active = (self.deviceui.mix.game_state.as_ref()).map(|l| l.key);
                    crate::game_states_ui::show(
                        ui.ctx(),
                        &self.words,
                        &view,
                        &live,
                        active,
                        profile,
                        &mut self.gamestatesui,
                        &mut out,
                    );
                }
                if !self.fonts_found {
                    ui.label(self.words.get("font.missing", &[]));
                }
            });
        // Read again from the title bar's version, over the GUI.
        if let Some(o) = &mut self.opening {
            o.guide = home.guide;
            let closed = crate::opening_ui::over(ui.ctx(), &self.words, o);
            if std::mem::take(&mut o.open_guide) {
                self.gui.send(Command::OpenGuide(None));
            }
            if closed {
                self.opening = None;
            }
        }
        // The share's toast asks only while Off, never over the doctor, first run or a dialog.
        let quiet = state != EngineState::Off
            || self.doctor.open
            || (home.doctor.as_deref()).is_some_and(|d| d.first_run)
            || ui.ctx().memory(|m| m.top_modal_layer()).is_some();
        // The stack first, the share's toast apart above it (point 7).
        // An asking toast asks when the share would: Off, no doctor, first run, dialog or setup walk over it.
        let ask = !quiet && !self.setup_turn.running();
        let stack = self.toasts(ui.ctx(), -52.0, ask, &mut out);
        let above = if stack > 0.0 { stack + 10.0 } else { 0.0 };
        crate::led_share::toast(
            ui.ctx(),
            &self.words,
            home.doctor.as_deref(),
            &mut self.share,
            quiet,
            -52.0 - above,
            &mut out,
        );
        self.tutorial(ui.ctx(), state == EngineState::On, &mut out);
        // The live output window, while open (it goes with the main window to the tray: `logic`).
        self.homeui.live.show(ui.ctx(), &self.words, &self.gui);
        self.homeui.live.sync(self.homeui.live.open(), &self.gui);
        self.catalogue(ui.ctx(), &home, state == EngineState::On, &mut out);
        // Undo / redo of profile edits: Ctrl+Z, Ctrl+Y (and Ctrl+Shift+Z). The controller decides when
        // they apply (Off or On). Not while a text field has the keyboard (a name being typed): Ctrl+Z is the field's
        // own undo there (it undid the last mode added instead). Nor while a dialog or the
        // conditions editor is open: they hold no undo of their own, and the change behind them wouldn't show
        // ("silent changes are bad changes").
        let typing = ui.ctx().egui_wants_keyboard_input();
        let covered =
            ui.ctx().memory(|m| m.top_modal_layer()).is_some() || self.deviceui.conditions_open();
        let (undo, redo) = ui.input_mut(|i| {
            if typing {
                return (false, false);
            }
            if covered {
                // Taken, so nothing else reads them either.
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
                i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                );
                return (false, false);
            }
            let redo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y)
                || i.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::Z,
                );
            (i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z), redo)
        });
        // Hold inputs: its key combination is Windows' (the app's `hold_key`), in game and here alike (DESIGN.md "Hold
        // inputs"); the headers' orange line follows.
        self.homeui.live.held.set(self.gui.held());
        self.deviceui.held = self.gui.held();
        let key = self.gui.hold_key();
        if *self.homeui.live.hold_key.borrow() != key {
            self.homeui.live.hold_key.replace(key.clone());
            self.deviceui.hold_key = key;
        }
        // A cycle held in its editor (a row with no value) takes the Ctrl+Z itself: back to its last saved version.
        if undo && !self.deviceui.undo_held() {
            out.push(Command::Undo);
        }
        // Nor a Ctrl+Y behind a held cycle: it would change the profile under the editor, unseen.
        if redo && !self.deviceui.holds_cycle() {
            out.push(Command::Redo);
        }
        for command in out {
            self.gui.send(command);
        }
        // Whether a field has the keyboard now: the next frame's Escape is that field's (theme::escape_closes).
        theme::note_typing(ui.ctx());

        // A shown toast's time left (only charged while seen: an unseen one just waits for the next look).
        let next = (self.notifications.next_end()).map_or(LOOK_EVERY, |left| left.min(LOOK_EVERY));
        ui.ctx().request_repaint_after(next);
        self.gui.watch().due_after(next);
    }
}

impl Window {
    /// The device view, each add-on's tab named: its user's name, else its own ("Star Citizen telemetry"), worded here
    /// once per view (the controller doesn't word).
    /// The live inputs, each add-on's values (sent by name) on `view`'s lines, once per hand-over.
    fn live_inputs(&self, view: &Arc<DeviceView>) -> Arc<LiveInputs> {
        let sent = self.gui.inputs();
        if sent.games.is_empty() || view.games.is_empty() {
            return sent;
        }
        let mut cache = self.games_live.borrow_mut();
        if let Some((from, for_view, shown)) = cache.as_ref()
            && Arc::ptr_eq(from, &sent)
            && Arc::ptr_eq(for_view, view)
        {
            return shown.clone();
        }
        let shown = Arc::new(crate::game_lines::live(&sent, &view.games));
        *cache = Some((sent, view.clone(), shown.clone()));
        shown
    }

    /// The controls catalogue's window, over whatever asked for it: a menu, an editor, an add-on's card. Before the
    /// window's own Ctrl+Z: while it's open, the keys are its own.
    fn catalogue(
        &mut self,
        ctx: &egui::Context,
        home: &crate::model::HomeView,
        on: bool,
        out: &mut Vec<Command>,
    ) {
        use crate::catalogue::{Edit, Named, Window as Catalogue};
        use crate::catalogue_ui as cui;
        let of = |device| home.catalogues.iter().find(|c| c.device == device);
        if let Some(ask) = cui::take(ctx)
            && let Some(view) = of(ask.device)
        {
            let mut win = match &ask.control {
                Some(name) => Catalogue::at(view, name),
                None => Catalogue::new(view),
            };
            win.used_for = ask.used_for;
            if let (true, Some(id)) = (ask.rename, win.open.clone()) {
                win.name(Named::Control(id.clone()), &id);
            }
            self.catalogue = Some(win);
            self.catalogue_asks += 1;
            out.push(Command::Catalogue {
                device: ask.device,
                ask: self.catalogue_asks,
                edit: Edit::Open {
                    other: crate::catalogue::category_words(&self.words, None),
                },
            });
        }
        let Some(win) = &mut self.catalogue else {
            return;
        };
        let device = win.device;
        // Its add-on left the add-ons folder.
        let Some(view) = of(device).cloned() else {
            self.catalogue = None;
            return;
        };
        let live = self.gui.inputs();
        let state = (home.cards.iter().find(|c| c.id == device)).and_then(|c| c.addon.as_ref());
        let connected = on
            && state.is_some_and(|a| {
                matches!(
                    a.state,
                    sidestick_core::game::addon::AddonState::Connected { .. }
                )
            });
        let around = cui::Around {
            answers: &home.catalogue_said,
            now: live.games.get(&device).filter(|_| on),
            connected,
            trying: crate::own_form::Trying::now(on, state.map(|a| a.state)),
            no_room: state.filter(|_| on).map_or(&[], |a| &a.own_no_room),
        };
        let shown = cui::show(
            ctx,
            &self.words,
            &view,
            win,
            &around,
            &mut self.catalogue_asks,
            out,
        );
        for (old, new) in &shown.renamed {
            self.deviceui
                .command_renamed(&view.file.signature, old, new);
        }
        if shown.closed {
            self.catalogue = None;
        }
    }

    fn device_view(&self) -> Arc<DeviceView> {
        let built = self.gui.device();
        if !built
            .devices
            .iter()
            .any(|d| d.addon.is_some() && d.label.is_empty())
        {
            return built;
        }
        let mut cache = self.worded.borrow_mut();
        if let Some((from, language, shown)) = cache.as_ref()
            && Arc::ptr_eq(from, &built)
            && *language == self.language
        {
            return shown.clone();
        }
        let mut view = (*built).clone();
        for d in &mut view.devices {
            if let Some(game) = d.addon.as_ref().filter(|_| d.label.is_empty()) {
                d.label = self.words.get("home.addon_name", &[("game", game)]);
            }
        }
        let shown = Arc::new(view);
        *cache = Some((built, self.language, shown.clone()));
        shown
    }

    /// Where the window is, kept for the next one (egui says it in points after the zoom: scaled back). Minimized,
    /// nothing changes; maximized, only the flag (the place under it stays).
    fn follow_place(&mut self, ctx: &egui::Context) {
        if self.maximize_when_focused {
            if ctx.input(|i| i.viewport().focused) == Some(true) {
                self.maximize_when_focused = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
            return;
        }
        let zoom = ctx.zoom_factor();
        let (outer, inner, minimized, maximized) = ctx.input(|i| {
            let v = i.viewport();
            (v.outer_rect, v.inner_rect, v.minimized, v.maximized)
        });
        if minimized == Some(true) {
            return;
        }
        let maximized = maximized == Some(true);
        match (&mut self.place, outer, inner) {
            (Some(place), _, _) if maximized => place.maximized = true,
            (_, Some(outer), Some(inner)) => {
                self.place = Some(Place {
                    corner: egui::pos2(outer.min.x * zoom, outer.min.y * zoom),
                    size: inner.size() * zoom,
                    maximized,
                });
            }
            _ => {}
        }
    }

    /// The tray (DESIGN.md GUI "Views and navigation" point 4, "The app lives in the tray"): the dot's asks while
    /// this window is open, and the window closed to the tray once switched on (`[gui] tray`). The dot keeps itself
    /// current on its own thread.
    fn follow_tray(&mut self, ctx: &egui::Context) {
        use crate::tray::Ask;
        let Some(dot) = self.dot.clone() else {
            return;
        };
        while let Ok(ask) = dot.asks.try_recv() {
            match ask {
                Ask::Open => crate::tray::to_front(ctx),
                Ask::SwitchOff => {
                    self.gui.send(Command::SwitchOff);
                    self.screen = Screen::Home;
                    crate::tray::to_front(ctx);
                }
                // Closing the window ends the app and switches off; never asked (DESIGN.md "Quitting" point 2).
                Ask::Quit => {
                    self.handover.borrow_mut().quit = true;
                    self.closing.ours();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        // Only the notices that come in the tray open a window behind the game.
        let _ = (self.silent_open).open_now(self.notifications.serious(), false, false, false);
        if !self.gui.home_ready() {
            return;
        }
        let (state, _) = self.gui.state();
        // Started in the tray, then opened before the switch on went ahead: nothing waits for it any more here.
        let waits = self
            .gui
            .home()
            .verdict
            .as_ref()
            .is_some_and(|v| !v.allows(false));
        let _ = self.tray_rule.show_now(state, waits);
        if self.tray_rule.hide_now(state) {
            // Going to the tray closes the window.
            self.go_to_tray(ctx);
        }
    }

    /// The window closes, the app goes on in the tray (switched on with `[gui] tray`, or the quit question's Go to
    /// the tray).
    fn go_to_tray(&mut self, ctx: &egui::Context) {
        self.handover.borrow_mut().to_tray = true;
        self.closing.ours();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// The window's ✕, Alt+F4 or the taskbar's "Close window" (DESIGN.md "Quitting"): Off it closes (the app ends);
    /// On or switching on the close waits for the question ([`crate::quit_rule`]). The app's own closes go ahead.
    /// Read before each frame, so a minimized window asks too (it comes to the front).
    fn follow_close(&mut self, ctx: &egui::Context) {
        use crate::quit_rule::OnClose;
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        match self.closing.requested(self.gui.state().0) {
            OnClose::Close => {}
            OnClose::Ask => {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                crate::tray::to_front(ctx);
            }
            OnClose::Keep => ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose),
        }
    }

    /// "You're about to quit SideStick, are you sure?": Go to the tray (the default, on Enter),
    /// Quit, Cancel (or Escape, or a click beside it). In the warning boxes' look, orange.
    fn quit_question(&mut self, ctx: &egui::Context) {
        if !self.closing.asking() {
            return;
        }
        let orange = theme::level(sidestick_core::level::Level::Orange);
        let tray = self.dot.is_some();
        // Enter and Escape are ours while it shows: drawn first, it takes them before the profile dialog, the zone
        // panel or an editor underneath sees them.
        // Whatever modifier is still held (the Alt of Alt+F4).
        let (enter, escape) = ctx.input_mut(|i| {
            let keys = (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            );
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Enter | egui::Key::Escape,
                        ..
                    }
                )
            });
            keys
        });
        let (mut to_tray, mut quit, mut cancel) = (false, false, escape);
        let kind = crate::dialog::Kind::Question;
        let open = crate::dialog::show(ctx, "quit-question", orange, 460.0, kind, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.add_space(4.0);
            ui.label(
                RichText::new(self.words.get("quit.title", &[]))
                    .strong()
                    .sized(TextSize::Heading)
                    .color(orange),
            );
            ui.add_space(10.0);
            ui.add(egui::Label::new(self.words.get("quit.text", &[])).wrap());
            if tray {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.words.get("quit.tray_text", &[])).color(DARK.muted),
                    )
                    .wrap(),
                );
            }
            ui.add_space(18.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            let cancel_text = self.words.get("home.cancel", &[]);
            let (_, cancelled) = crate::dialog::buttons(ui, cancel_text, |ui| {
                if tray {
                    // The default: outlined, and Enter takes it.
                    let go = egui::Button::new(
                        RichText::new(self.words.get("quit.to_tray", &[])).strong(),
                    )
                    .stroke(Stroke::new(OUTLINE, orange));
                    if ui.add(go).clicked() || enter {
                        to_tray = true;
                    }
                }
                if ui.button(self.words.get("quit.quit", &[])).clicked() {
                    quit = true;
                }
            });
            cancel |= cancelled;
            ui.add_space(2.0);
            true
        });
        if to_tray {
            self.go_to_tray(ctx);
        } else if quit {
            self.closing.ours();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancel || !open {
            self.closing.cancel();
        }
    }

    /// The waiter's over, home from now: a red setup opens the doctor's window on its first red group, its cards open,
    /// at every launch while it's red; a red profile has its own list, opening by itself while
    /// Off (`home::go_no_go`). Not on the first run (its doctor opens by itself), nor while On, nor once a hung probe's
    /// report lands later (the doctor and the footer say it then).
    fn after_waiter(&mut self, ended: crate::waiter_ui::Ended, home: &HomeView) {
        let Some(report) = ended.report else {
            return;
        };
        let first_run = (home.doctor.as_deref()).is_some_and(|d| d.first_run);
        let off = self.gui.state().0 == EngineState::Off;
        let red = (sidestick_doctor::Group::ALL.into_iter())
            .find(|g| report.line(*g).status == sidestick_doctor::report::Status::Red);
        if let Some(group) = red
            && off
            && !first_run
        {
            let mut out = Vec::new();
            self.doctor.open_on(group, &mut out);
            for command in out {
                self.gui.send(command);
            }
        }
    }

    /// The notices that came since the last frame, worded, with the local time.
    fn take_notices(&mut self, view: &EngineView, home: &HomeView) {
        let now = self.clock.elapsed();
        // A refused edit: a mode "+" waiting for its new mode stops waiting (one coming back later by Ctrl+Z
        // isn't "the new one").
        let (refused, stopped) = take_notices(
            &self.gui,
            &self.words,
            &mut self.notifications,
            now,
            view,
            home,
        );
        if refused {
            self.modesui.refused();
            self.gamestatesui.refused();
        }
        // The doctor opens with its cause once Off (DESIGN.md "The doctor" point 9, step 5, case 2).
        if let Some(cause) = stopped {
            self.doctor.live.stopped(cause);
        }
        // The doctor open: its cards say it, no setup toast beside them.
        if self.doctor.open {
            self.notifications.hush_doctors();
        }
        if self.homeui.hard_stops {
            self.notifications.hush_not_hidden();
        }
        if self.column_open {
            self.notifications.read_all();
        }
    }

    /// Ctrl + / Ctrl - (egui's own keys) changed the scale: saved.
    fn save_zoom(&mut self, ctx: &egui::Context) {
        let zoom = ctx.zoom_factor();
        if (zoom - self.zoom).abs() > 0.001 {
            self.zoom = zoom;
            // Percent, within the bounds `settings.toml` allows.
            let percent = (zoom * 100.0).round().clamp(50.0, 300.0) as u16;
            self.gui.send(Command::SaveScale(percent));
        }
    }

    fn status_bar(
        &mut self,
        ui: &mut egui::Ui,
        state: EngineState,
        view: &EngineView,
        home: &HomeView,
    ) {
        let w = &self.words;
        let mut toggle = false;
        egui::Panel::bottom("status")
            .frame(
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 6))
                    .fill(DARK.panel)
                    .stroke(Stroke::new(OUTLINE, DARK.line)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (text, color) = match state {
                        EngineState::On => (w.get("engine.on", &[]), DARK.ok),
                        EngineState::Off => (w.get("engine.off", &[]), DARK.muted),
                        EngineState::Starting => (w.get("engine.starting", &[]), DARK.muted),
                        EngineState::Stopping => (w.get("engine.stopping", &[]), DARK.muted),
                    };
                    // Switching: a spinner, so a second of waiting doesn't look like a hang.
                    if matches!(state, EngineState::Starting | EngineState::Stopping) {
                        ui.spinner();
                    }
                    ui.label(RichText::new(text).color(color));
                    // "setup · profile" (DESIGN.md GUI "Levels"), each in its worst problem's level: the setup is
                    // the doctor's, the profile its last check; a click on the profile opens its list.
                    // The profile driving nothing yet says what to do instead of a count
                    // (a user who forgot what the next step is reads it in the footer).
                    let next_step = (self.homeui.issues.profile().iter()).find_map(|r| match r {
                        sidestick_core::go::Reason::NoDevices => Some("status.profile_no_devices"),
                        sidestick_core::go::Reason::Unmapped(_) => Some("status.profile_unmapped"),
                        _ => None,
                    });
                    let part = |ui: &mut egui::Ui, levels: &[Level], ok: &str, some: &str| {
                        let (level, text) = match levels.iter().max() {
                            None => (Level::Green, w.get(ok, &[])),
                            Some(&worst)
                                if let Some(key) = next_step
                                    && some == "status.profile_problems" =>
                            {
                                (worst, w.get(key, &[]))
                            }
                            Some(&worst) => (worst, w.count(some, levels.len(), &[])),
                        };
                        ui.add(
                            theme::Signed::new(level, text)
                                .sign_px(crate::look::FOOTER_SIGN)
                                .sense(egui::Sense::click()),
                        )
                    };
                    // The setup's words (short, no icon here; the doctor has the list): "setup OK",
                    // "setup needs your attention", "setup broken: needs a fix"; a click opens the doctor (Off).
                    let doctor = home.doctor.as_deref();
                    let summary = doctor.map(|d| crate::doctor_words::summary(w, &d.report));
                    let hint = match state == EngineState::On {
                        false => "doctor.icon_hint",
                        true => "doctor.icon_hint_on",
                    };
                    let hint = w.get(hint, &[("summary", summary.as_deref().unwrap_or(""))]);
                    let (level, words) = match doctor {
                        Some(d) => crate::doctor_words::footer(w, d),
                        None => (Level::Gray, w.get("status.setup_ok", &[])),
                    };
                    let clicked = ui
                        .add(
                            theme::Signed::new(level, words)
                                .sign_px(crate::look::FOOTER_SIGN)
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .hint(hint)
                        .clicked();
                    if clicked {
                        self.homeui.issues.doctor = true;
                    }
                    ui.label(RichText::new("·").color(DARK.faint));
                    let profile: Vec<Level> = self
                        .homeui
                        .issues
                        .profile()
                        .iter()
                        .map(sidestick_core::go::Reason::level)
                        .collect();
                    let clicked =
                        part(ui, &profile, "status.profile_ok", "status.profile_problems")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .hint(w.get("status.profile_hint", &[]))
                            .clicked();
                    if clicked {
                        self.homeui.issues.open = !self.homeui.issues.open;
                        // Asked from the footer: the dismissed ones show again ("1 problem",
                        // and the frame listed none).
                        if self.homeui.issues.open {
                            self.homeui.issues.show_dismissed();
                        }
                    }
                    if state == EngineState::On {
                        let vjoy = if view.vjoy.is_empty() {
                            w.get("status.no_vjoy", &[])
                        } else {
                            let list: Vec<String> = view.vjoy.iter().map(u8::to_string).collect();
                            w.get("status.vjoy", &[("list", &w.list(&list))])
                        };
                        ui.label(RichText::new(vjoy).color(DARK.muted));
                        // A dash between the vJoy list and the numbers.
                        ui.label(RichText::new("-").color(DARK.faint));
                        // The numbers, geeky on purpose: rate, thinking, CPU, memory.
                        let numbers = crate::wording::numbers(w, view.rate, view.numbers);
                        ui.label(RichText::new(numbers).color(DARK.muted));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let unread = self.notifications.unread();
                        let text = if unread == 0 {
                            w.get("notifications.bell_none", &[])
                        } else {
                            w.get("notifications.bell", &[("n", &unread.to_string())])
                        };
                        // Filled with the worst unread level (the bell is the exception to outlines).
                        let button = match self.notifications.worst_unread() {
                            Some(t) => egui::Button::new(RichText::new(text).color(Color32::WHITE))
                                .fill(theme::level(t)),
                            None => egui::Button::new(text),
                        };
                        let bell = ui.add(button);
                        self.homeui.anchors.insert("bell", bell.rect);
                        if bell.clicked() {
                            toggle = true;
                        }
                        // "?", the bug and About live in the title bar's strip.
                        // The language (DESIGN.md "Settings", Language): a dropdown showing the short name (never a
                        // flag), each language listed in its own words.
                        let now = crate::i18n::language();
                        egui::ComboBox::from_id_salt("footer-language")
                            .selected_text(w.get("language.short", &[]))
                            .width(0.0)
                            .show_ui(ui, |ui| {
                                for l in crate::i18n::Language::ALL {
                                    let name = l.words().get("language.name", &[]);
                                    if ui.selectable_label(l == now, name).clicked() && l != now {
                                        crate::i18n::set_language(l);
                                    }
                                }
                            });
                    });
                });
            });
        // One column on the right at a time: the notifications or the tutorials.
        if toggle {
            self.column_open = !self.column_open;
            // Its "Clear all" starts at "Clear" again each time.
            self.notifications.disarm();
            if self.column_open {
                self.notifications.read_all();
            }
        }
    }

    /// The big overlay of our own title bar (DESIGN.md "Our own title bar"), this frame.
    fn overlay_ui(&mut self, ctx: &egui::Context, home: &HomeView, out: &mut Vec<Command>) {
        let mut overlay = std::mem::take(&mut self.overlay);
        let startup = home.doctor.as_deref().map(|d| d.startup);
        let on = self.gui.state().0 == EngineState::On;
        let mut replay = None;
        let words = self.words.clone();
        crate::settings_ui::show(ctx, &words, &mut overlay, |ui, page| match page {
            crate::settings_ui::Page::Settings => crate::settings_ui::settings_page(
                ui,
                &words,
                startup,
                on,
                home,
                &mut self.choices,
                out,
            ),
            // The app signals' editor itself, in its tab.
            crate::settings_ui::Page::Signals => {
                let view = self.device_view();
                let key = self.homeui.live.hold_key.borrow().clone();
                // The combination as saved, not only as registered at the last switch-on: the row and the line under
                // it agree at once.
                let key = if self.choices.hold_key.is_empty() {
                    key
                } else {
                    crate::settings_ui::shown_combination(&self.choices.hold_key)
                };
                // Inputs held's row carries Hold inputs' combination (moved from Settings).
                let choices = &mut self.choices;
                let mut chosen = Vec::new();
                let mut beside = |ui: &mut egui::Ui, s: sidestick_core::signal::AppSignal| match s {
                    sidestick_core::signal::AppSignal::InputsHeld => {
                        crate::settings_ui::hold_key_inline(ui, &words, choices, &mut chosen);
                    }
                };
                crate::signals_ui::tab(
                    ui,
                    &words,
                    &view,
                    &key,
                    &mut self.signals,
                    &mut beside,
                    out,
                );
                out.append(&mut chosen);
            }
            crate::settings_ui::Page::Tutorials => replay = self.tutorials_page(ui),
        });
        self.overlay = overlay;
        // Its tab left or the overlay closed: the editor stops playing and lets go.
        if self.overlay.page != Some(crate::settings_ui::Page::Signals) {
            self.signals.leave_tab(out);
            // A combination being recorded stops with it (or F1 to F3 would wait for it).
            self.choices.stop_recording();
        }
        // The Settings tab left with a time still being typed: it's taken.
        if self.overlay.page != Some(crate::settings_ui::Page::Settings) {
            self.choices.times.settle(out);
        }
        // "Show me in context": the overlay steps aside so the tip shows where its thing is.
        if let Some(tip) = replay {
            self.overlay.page = None;
            match tutorial::is_walk(tip) {
                true => self.walk.again(tip),
                false => self.tips.replay(tip),
            }
        }
    }

    /// The Tutorials page of the big overlay (the column's look, laid out wide): the
    /// groups in two columns, the walks with them, the open tip's card in the third with "Reset all tutorials" under
    /// it. Returns the tip whose "Show me in context" was clicked.
    fn tutorials_page(&mut self, ui: &mut egui::Ui) -> Option<&'static str> {
        let mut opened = None;
        let mut replay = None;
        let mut reset = false;
        let groups: Vec<(String, Vec<(&'static str, bool)>)> = tutorial::GROUPS
            .iter()
            .map(|(group, tips)| {
                let list = tips
                    .iter()
                    .map(|&tip| {
                        let tip: &'static str = tutorial::TIPS
                            .into_iter()
                            .find(|t| *t == tip)
                            .expect("a grouped tip is a tip");
                        (tip, !self.tips.seen(tip))
                    })
                    .collect();
                (format!("tip.group.{group}"), list)
            })
            .chain(std::iter::once((
                "tip.walks".to_owned(),
                tutorial::WALKS
                    .iter()
                    .map(|(walk, _, _)| (*walk, !self.tips.walk_seen(walk)))
                    .collect(),
            )))
            .collect();
        // The groups spread over three columns in their order (the room used, no scroll); the open
        // tip's card in place of its row, as in the column.
        let sizes: Vec<usize> = groups.iter().map(|(_, tips)| tips.len() + 1).collect();
        let spread = tutorial::spread(&sizes, 3);
        // Clear of the third column on the right, the scroll bar's own lane beside it.
        ui.set_max_width(ui.available_width() - 22.0);
        ui.columns(3, |cols| {
            for (col, range) in cols.iter_mut().zip(spread) {
                for (title, tips) in &groups[range] {
                    col.label(
                        RichText::new(self.words.get(title, &[]).to_uppercase())
                            .color(DARK.faint)
                            .small(),
                    );
                    for &(tip, unseen) in tips {
                        if self.open_tip == Some(tip) {
                            replay = replay.or(self.open_tip_card(col, tip));
                            continue;
                        }
                        let title = self.words.get(&format!("tip.{tip}.title"), &[]);
                        if tip_row(col, title, unseen) {
                            opened = Some(tip);
                        }
                    }
                    col.add_space(14.0);
                }
            }
        });
        ui.add_space(6.0);
        ui.separator();
        // On the right, the words then the button.
        // Right under the line, one row tall (a layout alone would take the room's height and center in it).
        let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        let right = egui::Layout::right_to_left(egui::Align::Center);
        ui.allocate_ui_with_layout(row, right, |ui| {
            if ui.button(self.words.get("tip.reset", &[])).clicked() {
                reset = true;
            }
            ui.label(RichText::new(self.words.get("overlay.pick_tip", &[])).color(DARK.faint));
        });
        if opened.is_some() {
            self.open_tip = opened;
        }
        if reset {
            self.tips.reset();
            self.gui.send(Command::ResetTips);
        }
        replay
    }

    /// The tip open in the tutorials column, in the hints' sky blue outline. Returns it when "Show me in context"
    /// is clicked.
    fn open_tip_card(&self, ui: &mut egui::Ui, tip: &'static str) -> Option<&'static str> {
        let w = &self.words;
        let mut clicked = false;
        notice_frame(theme::HINT, DARK.card)
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(w.get(&format!("tip.{tip}.title"), &[])).strong());
                ui.label(
                    RichText::new(w.get(&format!("tip.{tip}.summary"), &[])).color(DARK.muted),
                );
                if let Some(line) = self.live_line(tip) {
                    ui.label(line);
                }
                ui.add_space(4.0);
                // A walk with its own ? by Done: no "Show me in context", its where line points at the ?.
                if tutorial::own_help(tip) {
                    ui.label(
                        RichText::new(w.get(&format!("tip.{tip}.where"), &[]))
                            .color(DARK.muted)
                            .small(),
                    );
                    return;
                }
                let here = self.on_screen.contains(tip);
                let button = ui.add_enabled(here, egui::Button::new(w.get("tip.in_context", &[])));
                clicked = button.clicked();
                if !here {
                    ui.label(
                        RichText::new(w.get(&format!("tip.{tip}.where"), &[]))
                            .color(DARK.faint)
                            .small(),
                    );
                }
            });
        clicked.then_some(tip)
    }

    /// A tip's live line, colored; `None` for a tip that isn't about editing.
    fn live_line(&self, tip: &str) -> Option<RichText> {
        let w = &self.words;
        let (text, tone) = match tutorial::live(tip)? {
            Live::Works { how: false } => (w.get("tip.live.works", &[]), Level::Green),
            Live::Works { how: true } => {
                let how = w.get(&format!("tip.{tip}.live"), &[]);
                (w.get("tip.live.works_how", &[("how", &how)]), Level::Green)
            }
            Live::OffOnly => (w.get("tip.live.off_only", &[]), Level::Red),
        };
        Some(
            RichText::new(text)
                .color(theme::level(tone))
                .sized(TextSize::Small),
        )
    }

    /// The notifications column on the right, newest first.
    fn column(&mut self, ui: &mut egui::Ui, out: &mut Vec<Command>) {
        let w = &self.words;
        let mut clear = false;
        egui::Panel::right("notifications")
            .exact_size(COLUMN_WIDTH)
            .frame(
                Frame::new()
                    .inner_margin(Margin::same(12))
                    .fill(DARK.bg)
                    .stroke(Stroke::new(OUTLINE * 0.5, DARK.line)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(w.get("notifications.title", &[])).color(DARK.muted));
                    // "Clear": right, inline with the title, only when it has something to clear;
                    // then "Clear all" (two stages, red and orange too on the second); then "Close",
                    // once empty.
                    {
                        let stage = self.notifications.clear_button();
                        let (word, hint) = match stage {
                            ClearStage::Some => ("notifications.clear", "notifications.clear_hint"),
                            ClearStage::All => {
                                ("notifications.clear_all", "notifications.clear_all_hint")
                            }
                            ClearStage::Close => {
                                ("notifications.close", "notifications.close_hint")
                            }
                        };
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            clear = ui
                                .small_button(w.get(word, &[]))
                                .hint(w.get(hint, &[]))
                                .clicked();
                        });
                    }
                });
                ui.add_space(6.0);
                if self.notifications.listed().next().is_none() {
                    ui.label(RichText::new(w.get("notifications.empty", &[])).color(DARK.muted));
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for e in self.notifications.listed().rev() {
                        let color = theme::level(e.level);
                        notice_frame(color, DARK.bg).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let title = if e.count > 1 {
                                format!(
                                    "{} ({})",
                                    e.title,
                                    w.get(
                                        "notifications.repeated",
                                        &[("n", &w.number(f64::from(e.count), 0))]
                                    )
                                )
                            } else {
                                e.title.clone()
                            };
                            ui.add(theme::Signed::new(e.level, title));
                            let small =
                                |text: String| RichText::new(text).color(DARK.muted).small();
                            if e.struck() {
                                // A fixed finding: its old title struck through, the clock not.
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(small(format!("{} · ", e.clock)));
                                    ui.label(small(e.detail.clone()).strikethrough());
                                });
                            } else if e.detail.is_empty() {
                                ui.label(small(e.clock.clone()));
                            } else {
                                ui.label(small(format!("{} · {}", e.clock, e.detail)));
                            }
                            show_file(ui, w, &e.notice, out);
                        });
                        ui.add_space(6.0);
                    }
                });
            });
        if clear && self.notifications.press_clear() {
            self.column_open = false;
            self.notifications.disarm();
        }
    }

    /// The walk under way ends as "Got it": seen for good (saved); the next walk of the view waits for another click.
    fn end_walk(&mut self, out: &mut Vec<Command>) {
        if let Some((name, _)) = self.walk.at() {
            self.walk = tutorial::Walk::default();
            out.push(Command::TipSeen(self.tips.see_walk(name)));
        }
        self.deviceui.touched = false;
    }

    /// The tip of the moment, if any (DESIGN.md "Tutorials"): the GUI darkened but for its subject, the tip
    /// beside it, never over it; nothing else answers clicks meanwhile ("let's pause here").
    fn tutorial(&mut self, ctx: &egui::Context, on: bool, out: &mut Vec<Command>) {
        self.output_tip_closed(out);
        // An editor's "?": its walk again, from the first step.
        if let Some(walk) = (self.ledui.take_walk_again())
            .or_else(|| self.modesui.take_walk_again())
            .or_else(|| self.deviceui.take_walk_again())
        {
            self.walk.again(walk);
        }
        // A click into the device view: its walks may start (not at launch, before anything is
        // touched). Leaving it forgets the click.
        let device = matches!(self.screen, Screen::Device);
        // Counted on release (a press would raise the shade under the user's own drag), not on a tip or a walk (their
        // overlays, Tooltip and above): closing a tip doesn't start a walk.
        let released = ctx
            .input(|i| {
                i.pointer
                    .primary_released()
                    .then(|| i.pointer.interact_pos())
            })
            .flatten();
        let on_overlay = released.is_some_and(|p| {
            ctx.layer_id_at(p)
                .is_some_and(|l| matches!(l.order, egui::Order::Tooltip | egui::Order::Debug))
        });
        self.deviceui.touched =
            device && (self.deviceui.touched || (released.is_some() && !on_overlay));
        let anchor_of = |t: &str| {
            self.homeui
                .anchors
                .get(t)
                .or_else(|| self.deviceui.anchors.get(t))
                .copied()
        };
        // "What the game gets" is about the live output window: on screen while it's open, shown inside it.
        let live_open = self.homeui.live.open();
        self.on_screen = (tutorial::TIPS.into_iter())
            .filter(|t| anchor_of(t).is_some() || (*t == "output" && live_open))
            .collect();
        // The onboarding's chain (DESIGN.md "The doctor" point 9, step 4): each tip done by what happened: a profile, a
        // device in it, the profile driving vJoy with nothing left to pre-map. Off and On alike: an upgraded user who
        // starts On settles the chain at once (On, the Pre-map button is never lit, and the
        // profile driving vJoy says enough).
        let home = self.gui.home();
        let first_run = (home.doctor.as_deref()).is_some_and(|d| d.first_run);
        let mapped;
        {
            let devices = home.cards.iter().any(|c| c.used);
            mapped = devices && home.maps_anything && !home.pre_map_lit;
            let progress = tutorial::Progress {
                profile: !home.profiles.is_empty(),
                devices,
                all_added: !home.cards.iter().any(crate::model::DeviceCard::addable),
                mapped,
            };
            for tip in self.tips.settle(progress) {
                out.push(Command::TipSeen(tip.to_string()));
            }
        }
        // First run ends by state (DESIGN.md "The doctor", first run, "How it ends"): Continue this
        // launch and the profile pre-mapped. A red left (a device not hidden yet) is said by its card and the footer, the
        // doctor doesn't open by itself.
        let stand = crate::first_run::Stand {
            first_run,
            continued: self.doctor.continued,
            mapped,
        };
        if stand.ends() && !self.first_run_marked {
            self.first_run_marked = true;
            out.push(Command::FirstRunDone { later: false });
        }
        // During first run's hard stops (Continue clicked, not pre-mapped yet), a device not hidden waits: one just added
        // isn't hidden yet, the pre-map comes first.
        let devices_in = home.cards.iter().any(|c| c.used);
        self.homeui.hard_stops = stand.hard_stops();
        let passes = |d: &crate::model::DoctorView| match stand.hard_stops() {
            true => crate::first_run::passes_but_hiding(&d.report),
            false => crate::first_run::passes(&d.report),
        };
        // Never over a dialog, the doctor's window or a device's setup: a tip waits for them to close (the "+ New" tip
        // showed over first run's doctor).
        // An editor's guided walk first (DESIGN.md "Each editor's help"): while its editor is open and it isn't seen, before
        // any tip and whatever the chain; hidden under a menu or a dialog of the editor's, kept at its step.
        let free = ctx.memory(|m| m.top_modal_layer()).is_none() && !egui::Popup::is_any_open(ctx);
        let view_free = !self.setupui.is_open()
            && !self.ledui.is_open()
            && !self.setup_turn.running()
            && !self.doctor.open
            // Nor over the Game states editor (it has no walk yet: once the module works as wanted).
            && !self.gamestatesui.is_open()
            // Nor during first run's stops, nor while the setup is red (as the tips).
            && !stand.holds_tips()
            && !(home.doctor.as_deref()).is_some_and(|d| !passes(d));
        let showing = tutorial::Showing {
            // The LED canvas over everything (opened from the tree editor too), then the mode tree editor (an overlay
            // over home or the actions page), then the actions page's editors.
            editor: match (self.ledui.is_open(), self.modesui.is_open()) {
                (true, _) => self.ledui.walk_name(),
                (false, true) => self.modesui.walk_name(),
                (false, false) if self.gamestatesui.is_open() => None,
                (false, false) => self.deviceui.editor_walk(),
            },
            // Never over the doctor, a device's setup, the LED canvas or the tree editor (as the tips): a mode made in
            // the tree editor waits for it to close before "Modes on the actions page".
            // "After the pre-map": once the pre-map is applied (not after "Later" on its chain tip).
            premap: device
                && mapped
                && self.deviceui.premap_shown()
                && view_free
                && !self.modesui.is_open(),
            zone: device && self.deviceui.zone_shown() && view_free && !self.modesui.is_open(),
            modes: device && self.deviceui.modes_shown() && view_free && !self.modesui.is_open(),
            on,
            touched: self.deviceui.touched,
        };
        // The tutorials column's "Show me in context" for a walk: its screen up.
        self.on_screen.extend(showing.editor);
        for (walk, up) in [
            ("walk_premap", showing.premap),
            ("walk_zone", showing.zone),
            ("walk_modes_page", showing.modes),
        ] {
            if up {
                self.on_screen.insert(walk);
            }
        }
        let due = tutorial::due(showing, |n| self.tips.walk_seen(n), self.walk.replaying());
        let mut walk_shown = self.walk.frame(due, free);
        // The view (an Arc load) only while a walk shows: the mode's name, the actions page's walk's look.
        let view = walk_shown.map(|_| self.device_view());
        // The steps shown: all of them, but "After the pre-map" skips its axis's or its button's tip on a device with none.
        let present: Vec<usize> = match (walk_shown, view.as_ref()) {
            (Some(("walk_premap", _)), Some(v)) => crate::premap_walk::present(v),
            (Some((name, _)), _) => (0..tutorial::steps(name)).collect(),
            _ => Vec::new(),
        };
        if walk_shown.is_some() {
            self.walk.settle(&present);
            walk_shown = self.walk.at();
        }
        // In Default, nothing to point at after all (a child mode drove vJoy, Default doesn't): no tip, the walk stops
        // being due there.
        if matches!(walk_shown, Some(("walk_premap", _))) && present.is_empty() {
            walk_shown = None;
        }
        // "Modes on the actions page": the view through the newest mode, on an inherited input, before its first tip
        // (DESIGN.md "Each editor's help" point 6); its second tip keeps the three buttons up, its third draws the demo.
        let page = walk_shown.filter(|(n, _)| *n == "walk_modes_page");
        // "Modes, the tree": its last tip lights "LED layer", nothing opened for the user.
        self.modesui.light_led_layer = walk_shown == Some(("walk_mode_tree", 3));
        let walk_spot = walk_shown.and_then(|(n, s)| match n {
            "walk_leds" | "walk_led_layer" => self.ledui.walk.at(s),
            "walk_mode_tree" => self.modesui.walk.at(s),
            _ => self.deviceui.walk_at(n, s),
        });
        let covered = ctx.memory(|m| m.top_modal_layer()).is_some()
            || walk_spot.is_some()
            || self.setupui.is_open()
            || self.ledui.is_open()
            || self.setup_turn.running()
            || self.doctor.open
            // Nor over a menu: its popup sits under the shade (the "+ New" menu, a card's "···").
            || egui::Popup::is_any_open(ctx)
            // First run: not before Continue, nor after "Close for now" on a chain tip (this launch).
            || stand.holds_tips()
            // Nor while the setup is red: "+ New" means nothing while SideStick can't see the sticks.
            || (home.doctor.as_deref()).is_some_and(|d| !passes(d));
        let current = match covered {
            true => None,
            false => self
                .tips
                .current(|t| anchor_of(t).is_some() || (t == "output" && live_open)),
        };
        let anchor = current.and_then(anchor_of).map(|r| r.expand(6.0));
        if let (Some(_), Some(view)) = (page, view.as_ref()) {
            self.deviceui.modes_walk_look(view, out);
        }
        // "After the pre-map": the view on the axis, then the button its tips point at.
        if let (Some(("walk_premap", step)), Some(view)) = (walk_shown, view.as_ref()) {
            self.deviceui.premap_walk_look(view, step, out);
        }
        self.shaded = (current.is_some() && anchor.is_some()) || walk_spot.is_some();
        self.deviceui.hold_hover = page.is_some_and(|(_, s)| s == 1);
        self.deviceui.modes_demo = page.is_some_and(|(_, s)| s == 2);
        self.output_tip(current);
        // The cards' tip shows an example problem on the first card, next frame on (home reads it).
        self.homeui.example = current == Some("cards");
        // Nor during first run's hard stops ("Nothing on vJoy yet" would frighten a new user).
        self.homeui.issues.hold = (current.is_some() && anchor.is_some())
            || walk_spot.is_some()
            || self.homeui.hard_stops;
        if let (Some((name, step)), Some(spot)) = (walk_shown, walk_spot) {
            // Where it is among the steps shown ("2 of 3"; "Got it" on the last shown).
            let pos = present.iter().position(|&s| s == step).unwrap_or(step);
            let of = present.len().max(pos + 1);
            // "LEDs in a mode" names the mode looked through.
            let mode = (view.as_ref())
                .and_then(|v| v.modes.iter().find(|l| l.mode.id == v.mode))
                .map_or(String::new(), |l| l.mode.name.clone());
            // "Modes, the tree"'s last tip names the profile's devices whose LEDs we can't drive yet (a device known to
            // have none isn't named), with "Send us a report".
            let unknown: Vec<&str> = (home.cards.iter())
                .filter(|c| c.used && c.leds_unknown)
                .map(|c| c.label.as_str())
                .collect();
            let unknown = (name == "walk_mode_tree" && step == 3 && !unknown.is_empty())
                .then(|| self.words.list(&unknown));
            // "After the pre-map"'s first tip names the axis and what it drives.
            let premap_axis = (name == "walk_premap")
                .then(|| view.as_ref().and_then(|v| crate::premap_walk::axis(v)))
                .flatten();
            let input = premap_axis.map_or(String::new(), |(c, _)| {
                crate::describe::input(&self.words, c)
            });
            let output = premap_axis.map_or(String::new(), |(_, t)| {
                crate::describe::target(&self.words, t)
            });
            let args = [
                ("mode", mode.as_str()),
                ("input", input.as_str()),
                ("output", output.as_str()),
            ];
            let shown = (name, (step, pos, of), &args[..]);
            match walk_tip(ctx, &self.words, shown, spot, unknown.as_deref()) {
                Some(WalkClick::Next) => {
                    if pos + 1 >= of {
                        self.end_walk(out);
                    } else {
                        self.walk.forward_in(&present);
                    }
                }
                Some(WalkClick::Back) => self.walk.back_in(&present),
                // The report's dialog opens over it (a modal: the walk waits under it, at its step).
                Some(WalkClick::Report) => self.homeui.report_problem = true,
                None => {}
            }
            return;
        }
        let (Some(tip), Some(anchor)) = (current, anchor) else {
            return;
        };
        let screen = ctx.content_rect();
        let around = [
            egui::Rect::from_min_max(screen.min, egui::pos2(screen.max.x, anchor.min.y)),
            egui::Rect::from_min_max(egui::pos2(screen.min.x, anchor.max.y), screen.max),
            egui::Rect::from_min_max(
                egui::pos2(screen.min.x, anchor.min.y),
                egui::pos2(anchor.min.x, anchor.max.y),
            ),
            egui::Rect::from_min_max(
                egui::pos2(anchor.max.x, anchor.min.y),
                egui::pos2(screen.max.x, anchor.max.y),
            ),
        ];
        let shade = Color32::from_black_alpha(170);
        // A tip of the onboarding's chain waits for its thing: the shade leaves a hole there, so the click goes through
        // to it ("+ New", the pre-map). Any other tip takes every click and drag: the rest of the GUI waits.
        let waits = tutorial::waits(tip);
        let parts: &[egui::Rect] = if waits { &around } else { &[screen] };
        for (i, part) in parts.iter().enumerate() {
            egui::Area::new(egui::Id::unique(("tip-shade", i)))
                .order(egui::Order::Tooltip)
                .fixed_pos(part.min)
                .show(ctx, |ui| {
                    ui.allocate_exact_size(part.size(), egui::Sense::click_and_drag());
                    let p = ui.painter();
                    match waits {
                        true => {
                            p.rect_filled(*part, 0.0, shade);
                        }
                        false => {
                            for r in around {
                                p.rect_filled(r, 0.0, shade);
                            }
                        }
                    }
                    if i == 0 {
                        p.rect_stroke(
                            anchor,
                            CornerRadius::same(RADIUS),
                            Stroke::new(1.5, DARK.text),
                            egui::StrokeKind::Outside,
                        );
                    }
                });
        }
        let as_area = |r: egui::Rect| Area {
            x: r.min.x,
            y: r.min.y,
            w: r.width(),
            h: r.height(),
        };
        let (x, y) = place(
            as_area(screen),
            as_area(anchor),
            TIP_SIZE.x,
            TIP_SIZE.y,
            12.0,
        );
        let w = &self.words;
        let mut closed = false;
        let mut live = self.live_line(tip);
        egui::Area::new(egui::Id::unique("tip"))
            .order(egui::Order::Debug)
            .fixed_pos(egui::pos2(x, y))
            .show(ctx, |ui| {
                notice_frame(DARK.muted, DARK.card)
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(TIP_SIZE.x - 32.0);
                        theme::tip_title(ui, w.get(&format!("tip.{tip}.title"), &[]));
                        ui.add_space(6.0);
                        let mut body = w.get(&format!("tip.{tip}.body"), &[]);
                        // The tray, when it's on (DESIGN.md GUI "Views and navigation" point 4).
                        if tip == "switch" && self.tray_rule.setting() {
                            body = format!("{body} {}", w.get("tip.switch.tray", &[]));
                        }
                        theme::tip_body(ui, &body);
                        if let Some(line) = live.take() {
                            ui.add_space(6.0);
                            ui.label(line);
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            // The chain's tip closes when its thing is clicked; "Later" puts it off for this session.
                            // "+ New"'s tip: "Later" puts it off; the add tip: "OK", and the tips pause until the
                            // pre-map is applied.
                            if waits {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    // The add tip's "OK" once a device is in the profile, then the Pre-map button's
                                    // tip (the hard stops).
                                    if tip == "add" {
                                        let ok = ui.add_enabled_ui(devices_in, |ui| {
                                            theme::suggested(ui, w.get("tip.ok", &[]))
                                        });
                                        if ok.inner.clicked() {
                                            closed = true;
                                        }
                                    }
                                    // First run: no way round them, the tips wait for their thing; otherwise "Later" puts the chain off and lets
                                    // the others go.
                                    if first_run || tip == "add" {
                                        return;
                                    }
                                    let later = egui::Button::new(
                                        RichText::new(w.get("tip.later", &[])).color(DARK.muted),
                                    );
                                    if ui.add(later).clicked() {
                                        closed = true;
                                        self.tip_for_good = false;
                                    }
                                });
                                return;
                            }
                            ui.checkbox(&mut self.tip_for_good, w.get("tip.never_again", &[]));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.button(w.get("tip.got_it", &[])).clicked() {
                                    closed = true;
                                }
                            });
                        });
                    });
            });
        if closed {
            self.tips.close(tip, self.tip_for_good);
            if self.tip_for_good {
                out.push(Command::TipSeen(tip.to_string()));
            }
            self.tip_for_good = true;
        }
    }

    /// The "output" tip, drawn in the live output window (its own viewport): its words handed there while it's the
    /// current tip, its "Got it" taken back here, where the tips are kept (DESIGN.md "Live output display", point 7).
    fn output_tip(&mut self, current: Option<&'static str>) {
        let w = &self.words;
        let ask = (current == Some("output")).then(|| crate::live::LiveTip {
            title: w.get("tip.output.title", &[]),
            body: w.get("tip.output.body", &[]),
            never_again: w.get("tip.never_again", &[]),
            got_it: w.get("tip.got_it", &[]),
        });
        self.homeui.live.ask_tip(ask);
    }

    /// "Got it" on the "output" tip in the live output window, taken before the current tip is picked: asked after,
    /// the tip was handed back for a frame and blinked.
    fn output_tip_closed(&mut self, out: &mut Vec<Command>) {
        if let Some(for_good) = self.homeui.live.take_tip_closed() {
            self.tips.close("output", for_good);
            if for_good {
                out.push(Command::TipSeen("output".to_string()));
            }
        }
    }

    /// New notifications bottom left, on a solid background (reads in dark mode), stacked (DESIGN.md
    /// "Notifications", point 7): folded, the newest in front and up to 2 tucked behind it; the mouse over it spreads
    /// it into a list, where a click sends one to the column. Placed above the status bar, never moving anything
    /// (DESIGN.md "Tutorials", global rule). Its height, for what sits above it.
    fn toasts(&mut self, ctx: &egui::Context, from: f32, ask: bool, out: &mut Vec<Command>) -> f32 {
        use crate::toast_stack as ts;
        let mouse = ctx.pointer_hover_pos().map(|p| [p.x, p.y]);
        let spread = [0, 1].map(|side: usize| {
            let rect = self.stacks[side].rect;
            ts::hovered(rect.map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]), mouse)
        });
        // Point 2: a toast's clock runs only while it can be seen, a tutorial's shade over it included.
        let front = ctx.input(|i| i.focused && !i.viewport().minimized.unwrap_or(false));
        let seen = front && !self.shaded && spread == [false; 2];
        let stack = self.notifications.look(self.clock.elapsed(), seen);
        // Hold inputs' key and what an update did, apart on the right.
        let (right, left): (Vec<usize>, Vec<usize>) = (stack.shown.iter()).partition(|&&i| {
            crate::notifications::on_the_right(&self.notifications.entries[i].notice)
        });
        let drawn = [(left, stack.in_bell), (right, 0)];
        let mut height = 0.0;
        let mut done = Vec::new();
        for (side, (shown, in_bell)) in drawn.into_iter().enumerate() {
            let (tall, click, answer) =
                self.toast_side(ctx, side, &shown, in_bell, spread[side], from, ask, out);
            // What sits above the toasts is on the left.
            if side == LEFT {
                height = tall;
            }
            done.push((click, answer));
        }
        // Acted on once both are drawn: their indexes hold until then.
        for (clicked, answered) in done {
            self.toast_done(clicked, answered);
        }
        height
    }

    /// One side's toasts drawn, as a stack of their own: its height, the toast clicked and the one answered, if any.
    #[allow(clippy::too_many_arguments)]
    fn toast_side(
        &mut self,
        ctx: &egui::Context,
        side: usize,
        toasts: &[usize],
        in_bell: usize,
        spread: bool,
        from: f32,
        ask: bool,
        out: &mut Vec<Command>,
    ) -> (f32, Option<usize>, Option<(usize, Answer)>) {
        use crate::toast_stack as ts;
        if toasts.is_empty() {
            self.stacks[side] = StackAs::default();
            return (0.0, None, None);
        }
        let mut clicked = None;
        let mut answered = None;
        let entries = &self.notifications.entries;
        let words = &self.words;
        // The move between folded and spread.
        let t = ts::ease(ctx.animate_bool_with_time(
            egui::Id::unique(("toast-spread", side)),
            spread,
            ts::SPREAD_TIME,
        ));
        // Each card's full height as last drawn (a new one: a guess for its first frame).
        let heights: Vec<f32> = (toasts.iter())
            .map(|&i| {
                (self.stacks[side].heights)
                    .get(&self.notifications.entries[i].slot)
                    .copied()
                    .unwrap_or(64.0)
            })
            .collect();
        let mut measured = std::collections::HashMap::new();
        let outline = Margin::same(OUTLINE as i8);
        let pad = Margin::symmetric(12, 10) + outline;
        let width = TOAST_WIDTH + pad.sum().x;
        let (corner, x) = match side {
            LEFT => (Align2::LEFT_BOTTOM, 16.0),
            // Beside the column when it's open, never over its lines.
            _ => (
                Align2::RIGHT_BOTTOM,
                -16.0 - if self.column_open { COLUMN_WIDTH } else { 0.0 },
            ),
        };
        let area = egui::Area::new(egui::Id::unique(("toast-stack", side)))
            .anchor(corner, [x, from])
            .order(egui::Order::Foreground);
        let shown = area.show(ctx, |ui| {
            // Always as tall as the stack spread: an anchored area is placed by its last
            // frame's size, so a size changing as it moves would bounce the front card; only the cards move inside it.
            let (space, _) = ui.allocate_exact_size(
                egui::vec2(width, PILL_ROOM + ts::height(&heights, 1.0)),
                egui::Sense::hover(),
            );
            let corner = space.left_bottom();
            let top = corner.y - ts::height(&heights, t);
            let mut drawn = egui::Rect::NOTHING;
            if in_bell > 0 {
                let room = egui::Rect::from_min_max(
                    egui::pos2(corner.x, top - 4.0 - PILL_ROOM),
                    egui::pos2(corner.x + width, top - 4.0),
                );
                let mut ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(room)
                        .layout(Layout::bottom_up(Align::Min)),
                );
                let n = in_bell.to_string();
                let line = words.get("notifications.in_bell", &[("n", &n)]);
                // On a solid pill: it floats over the cards like the toasts.
                Frame::new()
                    .fill(DARK.card)
                    .corner_radius(CornerRadius::same(RADIUS))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(&mut ui, |ui| {
                        ui.label(RichText::new(line).small().color(DARK.muted));
                    });
                drawn = drawn.union(ui.min_rect());
            }
            // Oldest first: each card is painted over the one behind it.
            for (k, &i) in toasts.iter().enumerate() {
                let e = &entries[i];
                let [l, top, r, b] = ts::card(&heights, k, width, t);
                let rect = egui::Rect::from_min_max(
                    corner + egui::vec2(l, top),
                    corner + egui::vec2(r, b),
                );
                drawn = drawn.union(rect);
                let color = theme::level(e.level);
                ui.painter().rect(
                    rect,
                    CornerRadius::same(RADIUS),
                    DARK.card,
                    Stroke::new(OUTLINE, color),
                    egui::StrokeKind::Inside,
                );
                // Its content, at full width (laid out the same however it's clipped, so its height reads), fading
                // in behind the front one as the stack spreads.
                let front = k + 1 == toasts.len();
                let inner = egui::Rect::from_min_size(
                    rect.min + egui::vec2(pad.left as f32, pad.top as f32),
                    egui::vec2(TOAST_WIDTH, f32::INFINITY),
                );
                // Spread, a click puts it away. Its click is sensed before its content, so the content's own widgets (the
                // link, an asking toast's buttons), drawn over it, take their clicks first.
                let card = (t >= 1.0).then(|| {
                    ui.interact(
                        rect,
                        egui::Id::unique(("toast", e.slot)),
                        egui::Sense::click(),
                    )
                });
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                child.set_clip_rect(rect.shrink(OUTLINE).intersect(ui.clip_rect()));
                child.set_opacity(if front { 1.0 } else { t * t });
                let (own, answer) = toast_content(&mut child, words, e, ask, out);
                // An answer only from a card that can be seen: the front one, or any once spread.
                if let Some(answer) = answer.filter(|_| front || t >= 1.0) {
                    answered = Some((i, answer));
                }
                measured.insert(e.slot, child.min_rect().height() + pad.sum().y);
                let over_own = own.is_some_and(|own| {
                    ctx.pointer_hover_pos().is_some_and(|pos| own.contains(pos))
                });
                if card.is_some_and(|c| c.clicked()) && !over_own {
                    clicked = Some(i);
                }
            }
            drawn
        });
        // A card's height changed (a wait turned into its end in place): drawn again at once with it.
        let was = &mut self.stacks[side];
        if measured != was.heights {
            ctx.request_repaint();
        }
        was.heights = measured;
        // An anchored area is placed by its last frame's size: a new size (one toast more or less) is drawn again at
        // once, not up to a look later.
        let size = shown.response.rect.size();
        if was.size != size {
            was.size = size;
            ctx.request_repaint();
        }
        // What the mouse spreads, and what sits above: the cards as drawn, not the room kept for them.
        let rect = shown.inner;
        was.rect = Some(rect);
        (rect.height(), clicked, answered)
    }

    /// A toast answered or clicked, put away.
    fn toast_done(&mut self, clicked: Option<usize>, answered: Option<(usize, Answer)>) {
        // An asking toast answered: "Later" puts it away, its setup opens (the doctor's walk over its devices).
        if let Some((i, answer)) = answered {
            self.notifications.dismiss(i);
            match answer {
                Answer::Later => {}
                Answer::SetUp(part, devices) => self.doctor.setups = Some((part, devices)),
                Answer::WhatsNew(signature) => self.choices.addons.show_log_of = Some(signature),
                Answer::AppWhatsNew => {
                    self.opening = Some(crate::opening_ui::OpeningUi::whats_new());
                }
            }
            return;
        }
        if let Some(i) = clicked {
            // The doctor's toast opens the doctor (Off).
            if crate::notifications::doctors(&self.notifications.entries[i].notice) {
                self.homeui.issues.doctor = true;
            }
            // A spikes toast opens that device's file, on home (live health, point 3).
            if let sidestick_core::notice::Notice::Spikes { device, .. } =
                self.notifications.entries[i].notice
            {
                self.homeui.file = Some(device);
                self.screen = Screen::Home;
            }
            self.notifications.dismiss(i);
        }
    }
}

/// The toasts' sides, by their place in the window's `stacks`: the left one, then the right one (Hold inputs' key alone).
const LEFT: usize = 0;

/// A side's toasts as last drawn.
#[derive(Debug, Default)]
struct StackAs {
    /// The cards, for the mouse that spreads them.
    rect: Option<egui::Rect>,
    /// Each card's full height, by its slot.
    heights: std::collections::HashMap<u64, f32>,
    /// The area's size: an anchored one is placed by its last frame's.
    size: egui::Vec2,
}

/// An asking toast's answer.
enum Answer {
    Later,
    SetUp(crate::setup_flow::Part, Vec<DeviceId>),
    /// An add-on updated: "What's new" in it, by its signature.
    WhatsNew(String),
    /// SideStick updated: its own "What's new".
    AppWhatsNew,
}

/// One toast's content: its title (a ✕ when it waits for a click), detail, a file's link, an asking toast's buttons
/// while it may ask. What takes its own clicks (the link, the buttons: its rect, when shown) and an answer, if one came.
fn toast_content(
    ui: &mut egui::Ui,
    words: &Words,
    e: &crate::notifications::Entry,
    ask: bool,
    out: &mut Vec<Command>,
) -> (Option<egui::Rect>, Option<Answer>) {
    let asks = crate::notifications::asks(&e.notice);
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.set_width(TOAST_WIDTH);
    let closes = e.toast == Toast::UntilClicked && asks.is_none();
    ui.horizontal(|ui| {
        // Wrapped inside the card, room left for its ✕ (a long title ran off the card and took
        // the detail's width with it).
        let room = if closes {
            TOAST_WIDTH - 18.0
        } else {
            TOAST_WIDTH
        };
        ui.allocate_ui_with_layout(egui::vec2(room, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.add(theme::Signed::new(e.level, e.title.as_str()).wrap())
        });
        if closes {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new("✕").color(DARK.muted));
            });
        }
    });
    if !e.detail.is_empty() {
        let detail = RichText::new(&e.detail);
        ui.label(match e.struck() {
            true => detail.strikethrough(),
            false => detail,
        });
    }
    let mut answer = None;
    let mut link = show_file(ui, words, &e.notice, out);
    // An add-on updated: its change log, one click away; nothing opens by itself.
    if let sidestick_core::notice::Notice::AddonPlaced {
        signature,
        how: Some(sidestick_core::game::install::How::Update),
        ..
    } = &e.notice
    {
        let new = ui.link(words.get("addon_list.whats_new", &[]));
        if new.clicked() {
            answer = Some(Answer::WhatsNew(signature.clone()));
        }
        link = Some(new.rect);
    }
    if matches!(&e.notice, sidestick_core::notice::Notice::AppUpdated { .. }) {
        let new = ui.link(words.get("addon_list.whats_new", &[]));
        if new.clicked() {
            answer = Some(Answer::AppWhatsNew);
        }
        link = Some(new.rect);
    }
    // Its question, while it may ask (Off: the setups run Off): "Later", then its setup (the tryout's look).
    let buttons = asks.filter(|_| ask).map(|(part, devices)| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button(words.get("doctor.helper.later", &[])).clicked() {
                answer = Some(Answer::Later);
            }
            let word = match part {
                crate::setup_flow::Part::Axes => "doctor.helper.calibrate",
                crate::setup_flow::Part::Leds => "doctor.helper.set_up",
            };
            if theme::suggested(ui, words.get(word, &[])).clicked() {
                answer = Some(Answer::SetUp(part, devices));
            }
        })
        .response
        .rect
    });
    let own = match (link, buttons) {
        (Some(a), Some(b)) => Some(a.union(b)),
        (a, b) => a.or(b),
    };
    (own, answer)
}

/// "Show in folder" under a notification about a file (a profile's backup zip): Explorer opens there. Its rect,
/// when shown.
fn show_file(
    ui: &mut egui::Ui,
    w: &Words,
    notice: &sidestick_core::notice::Notice,
    out: &mut Vec<Command>,
) -> Option<egui::Rect> {
    let file = notice.file()?;
    let link = ui.link(w.get("notifications.show_file", &[]));
    if link.clicked() {
        out.push(Command::ShowFile(file.to_string()));
    }
    Some(link.rect)
}

/// A notification's frame: its level's color as a fine outline.
/// A walk's buttons.
enum WalkClick {
    Back,
    Next,
    /// "Send us a report" ("Modes, the tree"'s last tip, a device whose LEDs we don't know): the report's dialog.
    Report,
}

/// The walk's width: a little wider than a tip, its texts are longer.
const WALK_WIDTH: f32 = 380.0;

/// One step of an editor's guided walk (DESIGN.md "Each editor's help"): the rest darkened but `spot`, nothing else
/// answers (no way out: a walk shows once), the step beside it, never over it:
/// "1 of 4", its title and text, "Back" (from the second) and "Next" ("Got it" on the last).
/// A walk's tip as shown: its name, its step (for its words) with its place among the steps shown and how many, and
/// its words' values.
type Shown<'a> = (&'a str, (usize, usize, usize), &'a [(&'a str, &'a str)]);

fn walk_tip(
    ctx: &egui::Context,
    w: &Words,
    (name, (step, pos, steps), args): Shown,
    spot: egui::Rect,
    unknown_leds: Option<&str>,
) -> Option<WalkClick> {
    let screen = ctx.content_rect();
    let cut = spot.expand(6.0);
    let around = [
        egui::Rect::from_min_max(screen.min, egui::pos2(screen.max.x, cut.min.y)),
        egui::Rect::from_min_max(egui::pos2(screen.min.x, cut.max.y), screen.max),
        egui::Rect::from_min_max(
            egui::pos2(screen.min.x, cut.min.y),
            egui::pos2(cut.min.x, cut.max.y),
        ),
        egui::Rect::from_min_max(
            egui::pos2(cut.max.x, cut.min.y),
            egui::pos2(screen.max.x, cut.max.y),
        ),
    ];
    let shade = Color32::from_black_alpha(170);
    // Every click taken: the walk has no way out.
    egui::Area::new(egui::Id::unique("walk-shade"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            let p = ui.painter();
            for r in around {
                p.rect_filled(r, 0.0, shade);
            }
            p.rect_stroke(
                cut,
                CornerRadius::same(RADIUS),
                Stroke::new(1.5, DARK.text),
                egui::StrokeKind::Outside,
            );
        });
    let as_area = |r: egui::Rect| Area {
        x: r.min.x,
        y: r.min.y,
        w: r.width(),
        h: r.height(),
    };
    // Its height from the last frame (the texts differ by step), a guess the first time.
    let id = egui::Id::unique("walk-height");
    let h = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(240.0);
    let (x, y) = place(as_area(screen), as_area(spot), WALK_WIDTH, h, 12.0);
    let mut click = None;
    let shown = egui::Area::new(egui::Id::unique("walk"))
        .order(egui::Order::Debug)
        .fixed_pos(egui::pos2(x, y))
        .show(ctx, |ui| {
            notice_frame(DARK.muted, DARK.card)
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(WALK_WIDTH - 32.0);
                    let n = (pos + 1).to_string();
                    let of = steps.to_string();
                    let count = w.get("tip.walk.count", &[("n", &n), ("of", &of)]);
                    ui.label(RichText::new(count).color(DARK.faint).small());
                    // Its words by the step itself: a skipped one leaves a gap in the count, not in the words.
                    let key = format!("tip.{name}.{}", step + 1);
                    theme::tip_title(ui, w.get(&format!("{key}.title"), args));
                    ui.add_space(6.0);
                    theme::tip_body(ui, &w.get(&format!("{key}.body"), args));
                    // The devices of the profile whose LEDs we can't drive yet, and the way to tell us.
                    if let Some(devices) = unknown_leds {
                        ui.add_space(6.0);
                        let line = w.get(&format!("{key}.unknown"), &[("devices", devices)]);
                        theme::tip_body(ui, &line);
                        ui.add_space(4.0);
                        if ui.link(w.get(&format!("{key}.report"), &[])).clicked() {
                            click = Some(WalkClick::Report);
                        }
                    }
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let last = pos + 1 == steps;
                        let next = match last {
                            true => w.get("tip.got_it", &[]),
                            false => w.get("tip.walk.next", &[]),
                        };
                        if theme::suggested(ui, next).clicked() {
                            click = Some(WalkClick::Next);
                        }
                        if pos > 0 && ui.button(w.get("tip.walk.back", &[])).clicked() {
                            click = Some(WalkClick::Back);
                        }
                    });
                });
        });
    ctx.data_mut(|d| d.insert_temp(id, shown.response.rect.height()));
    click
}

pub(crate) fn notice_frame(color: Color32, fill: Color32) -> Frame {
    Frame::new()
        .stroke(Stroke::new(OUTLINE, color))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 8))
        .fill(fill)
}

/// The local time, "22:41".
fn local_clock() -> String {
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Windows' own fonts, read from its fonts folder (nothing bundled). Segoe UI for text,
/// Segoe UI Symbol for the symbols it lacks, Consolas for numbers in columns. False if Segoe UI is missing.
fn load_fonts(ctx: &egui::Context) -> bool {
    let dir = std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts");
    let mut fonts = FontDefinitions::empty();
    let mut add = |name: &str, file: &str, families: &[FontFamily]| -> bool {
        let Ok(bytes) = std::fs::read(dir.join(file)) else {
            return false;
        };
        // Half a point up (only drawn: the layout stays): with the buttons' padding (theme.rs), the text looks centered in
        // its outline. Every font alike, so a symbol stays level with its text.
        let tweak = egui::epaint::text::FontTweak {
            y_offset: -0.5,
            ..Default::default()
        };
        fonts.font_data.insert(
            name.to_string(),
            Arc::new(FontData::from_owned(bytes).tweak(tweak)),
        );
        for family in families {
            fonts
                .families
                .entry(family.clone())
                .or_default()
                .push(name.to_string());
        }
        true
    };
    let found = add(
        "Segoe UI",
        "segoeui.ttf",
        &[FontFamily::Proportional, FontFamily::Monospace],
    );
    add("Consolas", "consola.ttf", &[]);
    add(
        "Segoe UI Symbol",
        "seguisym.ttf",
        &[FontFamily::Proportional, FontFamily::Monospace],
    );
    // Consolas first for monospace, when it's there.
    if fonts.font_data.contains_key("Consolas")
        && let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace)
    {
        mono.insert(0, "Consolas".to_string());
    }
    ctx.set_fonts(fonts);
    found
}

/// The default drawing: the graphics card, through Vulkan or DX12 (wgpu picks), never OpenGL. egui-wgpu's default
/// adds wgpu's OpenGL backend, which keeps a hidden window on a thread that never answers its messages: Windows
/// takes the whole app for hung at a logoff, waits 5 s and ends it before our shutdown watch is asked, so the switch
/// off never ran (EDGE_CASES E5). Our fallbacks are DX12 and WARP, never OpenGL.
fn gpu_drawing() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::wgpu;
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12;
    eframe::egui_wgpu::WgpuSetup::CreateNew(setup)
}

/// `[gui] drawing = "dx12"` (the first fallback): the graphics card through DX12 instead of the Vulkan wgpu picks on
/// the Radeon, the high-performance one when there are two.
fn dx12_drawing() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::wgpu;
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.power_preference = wgpu::PowerPreference::HighPerformance;
    eframe::egui_wgpu::WgpuSetup::CreateNew(setup)
}

/// `[gui] drawing = "cpu"` (the fallback): Windows' own software drawing (WARP, through DX12), which
/// never waits behind the game in the graphics card's queue. Without it (a stripped Windows), the first DX12
/// adapter: the window still opens, and the session log says which it got.
fn cpu_drawing() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::wgpu;
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.native_adapter_selector = Some(Arc::new(|adapters, _surface| {
        adapters
            .iter()
            .find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu)
            .or_else(|| adapters.first())
            .cloned()
            .ok_or_else(|| "no DX12 adapter".to_string())
    }));
    eframe::egui_wgpu::WgpuSetup::CreateNew(setup)
}

/// `SIDESTICK_GUI_PANIC=<seconds>`: every window crashes that long after it opened (testing the reopen).
fn test_panic_after() -> Option<Duration> {
    static AFTER: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    *AFTER.get_or_init(|| {
        std::env::var("SIDESTICK_GUI_PANIC")
            .ok()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .map(Duration::from_secs)
    })
}

/// The frame trace's repaint causes (`SIDESTICK_FRAME_TRACE`, to hunt redraws at rest):
/// what asked for this viewport's frame, as `file:line`, the file's name only.
pub(crate) fn cause_names(ctx: &egui::Context) -> Vec<String> {
    (ctx.repaint_causes().into_iter())
        .map(|c| {
            let file = c.file.rsplit(['/', '\\']).next().unwrap_or(c.file);
            match c.reason.is_empty() {
                true => format!("{file}:{}", c.line),
                false => format!("{file}:{} ({})", c.line, c.reason),
            }
        })
        .collect()
}

/// One tip's row in the Tutorials overlay: the sky blue dot when not seen yet, in a fixed place on the left so the
/// titles never move, then its title. True when clicked.
fn tip_row(ui: &mut egui::Ui, title: String, unseen: bool) -> bool {
    let row = ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
        if unseen {
            ui.painter().circle_filled(dot.center(), 3.0, theme::HINT);
        }
        ui.label(title);
    });
    ui.interact(
        row.response.rect,
        row.response.id.with("open"),
        egui::Sense::click(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
}
