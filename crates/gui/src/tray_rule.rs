//! The tray's rules (DESIGN.md GUI "Views and navigation" point 4): when the window goes to the tray, when the
//! icon shows, and the icon's picture. Pure, tested anywhere; the icon itself is `tray.rs` (Windows).
//!
//! Behind `[gui] tray` and `[gui] start_in_tray` in `settings.toml`, both off by default.

use sidestick_core::level::Level;

use crate::model::EngineState;

/// Follows the engine's state, frame after frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayRule {
    /// `[gui] tray`: switching on hides the window.
    hide_on_switch: bool,
    /// `[gui] start_in_tray`: the app started with no window (switched on by itself).
    started_in_tray: bool,
    /// Still hidden since the start, waiting for the switch on to go ahead or not.
    waiting: bool,
    last: EngineState,
}

impl TrayRule {
    /// `tray`: `[gui] tray`; `start_in_tray`: `[gui] start_in_tray` (or `gui --start-in-tray`).
    pub fn new(tray: bool, start_in_tray: bool) -> Self {
        Self {
            hide_on_switch: tray,
            started_in_tray: start_in_tray,
            waiting: start_in_tray,
            last: EngineState::Off,
        }
    }

    /// After a window crash (`[gui] tray`): the state as it is now, so a window reopened while On doesn't go back to
    /// the tray at once (only a new switch on hides it), and nothing waits for the start's switch on any more.
    pub fn after_crash(tray: bool, start_in_tray: bool, state: EngineState) -> Self {
        Self {
            waiting: false,
            last: state,
            ..Self::new(tray, start_in_tray)
        }
    }

    /// `[gui] tray` changed in the startup choices: from the next switch on.
    pub fn set_hide_on_switch(&mut self, tray: bool) {
        self.hide_on_switch = tray;
    }

    /// The tray is used at all: either setting.
    pub fn setting(&self) -> bool {
        self.hide_on_switch || self.started_in_tray
    }

    /// The state seen this frame. `true` once, the frame the engine became On (switching on, `gui --on`
    /// included): the window goes to the tray. Shown again while On, it stays shown.
    pub fn hide_now(&mut self, state: EngineState) -> bool {
        let was = std::mem::replace(&mut self.last, state);
        self.hide_on_switch && state == EngineState::On && was != EngineState::On
    }

    /// Started in the tray: `true` once when the switch on at the start can't go ahead by itself (go / no-go
    /// refuses it, or would ask first: `waits`), so the window shows its reasons. Once On, never.
    pub fn show_now(&mut self, state: EngineState, waits: bool) -> bool {
        if !self.waiting {
            return false;
        }
        match state {
            EngineState::On => {
                self.waiting = false;
                false
            }
            EngineState::Off if waits => {
                self.waiting = false;
                true
            }
            _ => false,
        }
    }
}

/// The silent open behind the game (DESIGN.md GUI point 4, "Silent open"): in the tray while
/// On, an orange or red notice opens the window behind everything, never focused, so it's there when the user
/// alt-tabs. Waits while a game runs in exclusive fullscreen, then opens once it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SilentOpen {
    /// The orange and red notices seen so far ([`crate::notifications::Notifications::serious`]).
    seen: u64,
    /// One came while in the tray, not opened yet (exclusive fullscreen).
    pending: bool,
}

impl SilentOpen {
    /// The engine stopped by itself while in the tray: the window opens behind the game too,
    /// not in front (the controls are dead already; no focus pulled on top of that).
    pub fn stopped(&mut self) {
        self.pending = true;
    }

    /// Each look: `serious` notices so far, the window `hidden` in the tray, the engine `on`, a game in
    /// `exclusive` fullscreen. `true` once: open it behind, now.
    pub fn open_now(&mut self, serious: u64, hidden: bool, on: bool, exclusive: bool) -> bool {
        let came = serious > self.seen;
        self.seen = serious;
        if !hidden {
            // Shown already: nothing left to open.
            self.pending = false;
            return false;
        }
        // While Off, only a stop opens it (the stop's own notice is counted then too).
        self.pending |= came && on;
        if self.pending && !exclusive {
            self.pending = false;
            return true;
        }
        false
    }
}

/// Running, as the dot and its menu see it: On.
pub fn running(state: EngineState) -> bool {
    state == EngineState::On
}

/// The dot's color: the worst problem's level when there is one (the setup's and the
/// profile's, as in the footer), else green while running, gray otherwise.
pub fn color(state: EngineState, worst: Level) -> Level {
    if worst.to_fix() {
        worst
    } else if running(state) {
        Level::Green
    } else {
        Level::Gray
    }
}

/// The worst problem, as the footer counts them: the setup's and the profile's (read by the dot's own thread,
/// window or not).
pub fn worst(home: &crate::model::HomeView) -> Level {
    Level::worst(
        home.setup_problems().into_iter().chain(
            (home.profile_check.iter())
                .filter(|r| crate::issues::is_profile(r))
                .map(sidestick_core::go::Reason::level),
        ),
    )
}

/// The dot as it shows: its level and hover. `crashed`: the window crashed and no new one is open yet (waiting
/// out exclusive fullscreen): orange at least, its hover says so (DESIGN.md point 4).
pub fn dot_shown(
    w: &crate::i18n::Words,
    state: EngineState,
    home: &crate::model::HomeView,
    view: &crate::model::EngineView,
    crashed: bool,
) -> (Level, String) {
    let mut level = color(state, worst(home));
    let word = match state {
        EngineState::On => "engine.on",
        EngineState::Off => "engine.off",
        EngineState::Starting => "engine.starting",
        EngineState::Stopping => "engine.stopping",
    };
    let state_word = w.get(word, &[]);
    let tooltip = if crashed {
        level = Level::worst([level, Level::Orange]);
        w.get("tray.tooltip_crashed", &[("state", &state_word)])
    } else if running(state) {
        // While On, the hover shows the footer's numbers too.
        let numbers = crate::wording::numbers(w, view.rate, view.numbers);
        w.get(
            "tray.tooltip_on",
            &[("state", &state_word), ("numbers", &numbers)],
        )
    } else {
        w.get("tray.tooltip", &[("state", &state_word)])
    };
    (level, tooltip)
}

/// The icon: a dot of `rgb` on transparent, `size` × `size`, RGBA, its edge smoothed.
pub fn dot(size: u32, rgb: [u8; 3]) -> Vec<u8> {
    let center = size as f32 / 2.0;
    let radius = center - 1.0;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            // 1 inside, 0 outside, a pixel's width of blend on the edge.
            let cover = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            out.extend_from_slice(&rgb);
            out.push((cover * 255.0).round() as u8);
        }
    }
    out
}

/// Window crashes (DESIGN.md "Views and navigation" point 4, "No crash loop"): at most [`REOPENS`] new windows
/// within [`CRASHES_WITHIN`]; one more crash in that time stops the app.
pub const REOPENS: usize = 3;
/// Ten minutes (with one minute, a crash every 20 s would never stop, and that's a loop too).
pub const CRASHES_WITHIN: std::time::Duration = std::time::Duration::from_secs(600);

#[derive(Debug, Default)]
pub struct WindowCrashes(Vec<std::time::Instant>);

impl WindowCrashes {
    /// A window crashed at `now`: `true` if a new one opens, `false` if the app stops.
    pub fn reopen(&mut self, now: std::time::Instant) -> bool {
        self.0
            .retain(|t| now.saturating_duration_since(*t) < CRASHES_WITHIN);
        if self.0.len() >= REOPENS {
            return false;
        }
        self.0.push(now);
        true
    }

    /// How many crashes within [`CRASHES_WITHIN`] (for the terminal).
    pub fn recent(&self) -> usize {
        self.0.len()
    }

    /// A window crashed before this one (its notice).
    pub fn any(&self) -> bool {
        !self.0.is_empty()
    }
}

/// How long to wait before each new try when a window won't open (after the first one: a GPU driver reset takes
/// seconds). After the last wait, one more failure stops the app. A window crashing within [`QUICK_CRASH`] of its
/// opening takes them too.
pub const OPEN_WAITS: [std::time::Duration; 3] = [
    std::time::Duration::from_secs(3),
    std::time::Duration::from_secs(6),
    std::time::Duration::from_secs(15),
];

/// A window crashing this soon after its start likely never drew (a GPU reset making wgpu panic, not refuse): it
/// waits as one that won't open does, so four such crashes don't stop the app in milliseconds.
pub const QUICK_CRASH: std::time::Duration = std::time::Duration::from_secs(5);

/// Windows that won't open (`run_native` refusing, no panic): kept out of [`WindowCrashes`], with their own limit, a
/// wait before each try ([`OPEN_WAITS`]), so a GPU reset doesn't use up every try in milliseconds.
#[derive(Debug, Default)]
pub struct OpenFailures(usize);

impl OpenFailures {
    /// A window didn't open: how long to wait before the next try, `None` if the app stops.
    pub fn failed(&mut self) -> Option<std::time::Duration> {
        let wait = OPEN_WAITS.get(self.0).copied();
        self.0 += 1;
        wait
    }

    /// A window opened: the next failure starts the waits again.
    pub fn opened(&mut self) {
        self.0 = 0;
    }

    /// The first failure in a row (its notice: once, not at every try).
    pub fn first(&self) -> bool {
        self.0 == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_that_wont_open_is_tried_again_after_3_6_and_15_s_then_the_app_stops() {
        let s = std::time::Duration::from_secs;
        let mut fails = OpenFailures::default();
        assert_eq!(fails.failed(), Some(s(3)));
        assert!(fails.first());
        assert_eq!(fails.failed(), Some(s(6)));
        assert!(!fails.first());
        assert_eq!(fails.failed(), Some(s(15)));
        assert_eq!(fails.failed(), None);
        // One opened: the waits start again.
        fails.opened();
        assert_eq!(fails.failed(), Some(s(3)));
    }

    #[test]
    fn three_new_windows_in_ten_minutes_then_the_app_stops() {
        let t0 = std::time::Instant::now();
        let s = std::time::Duration::from_secs;
        let mut crashes = WindowCrashes::default();
        assert!(!crashes.any());
        assert!(crashes.reopen(t0));
        assert!(crashes.reopen(t0 + s(10)));
        assert!(crashes.reopen(t0 + s(20)));
        // A 4th within ten minutes (one every 20 s): stopped.
        assert!(!crashes.reopen(t0 + s(60)));
        // Spread out, they never stop it: the first ones have left the ten minutes.
        let mut crashes = WindowCrashes::default();
        for n in 0..10 {
            assert!(crashes.reopen(t0 + s(250 * n)), "crash {n}");
        }
        assert!(crashes.recent() <= REOPENS);
    }
    use EngineState::*;

    #[test]
    fn an_orange_or_red_notice_in_the_tray_opens_behind_once_after_exclusive_fullscreen() {
        let mut s = SilentOpen::default();
        // In the tray, On: nothing new, nothing.
        assert!(!s.open_now(0, true, true, false));
        // One comes: opened, once.
        assert!(s.open_now(1, true, true, false));
        assert!(!s.open_now(1, true, true, false));
        // One comes during exclusive fullscreen: waits, then opens when it ends.
        assert!(!s.open_now(2, true, true, true));
        assert!(!s.open_now(2, true, true, true));
        assert!(s.open_now(2, true, true, false));
        // The window shown meanwhile: the wait is over, nothing opens later.
        assert!(!s.open_now(3, true, true, true));
        assert!(!s.open_now(3, false, true, true));
        assert!(!s.open_now(3, true, true, false));
        // Ones that came while shown or Off don't open it once it's in the tray again.
        assert!(!s.open_now(4, false, true, false));
        assert!(!s.open_now(5, true, false, false));
        assert!(!s.open_now(5, true, true, false));
    }

    #[test]
    fn stopped_by_itself_in_the_tray_opens_behind_too_after_exclusive_fullscreen() {
        let mut s = SilentOpen::default();
        s.stopped();
        // Off now, in exclusive fullscreen: waits; then opens, once.
        assert!(!s.open_now(1, true, false, true));
        assert!(s.open_now(1, true, false, false));
        assert!(!s.open_now(1, true, false, false));
        // Shown meanwhile (switched off from the menu: in front): nothing more.
        s.stopped();
        assert!(!s.open_now(1, false, false, false));
        assert!(!s.open_now(1, true, false, false));
    }

    #[test]
    fn switching_on_hides_once_with_the_setting() {
        let mut rule = TrayRule::new(true, false);
        let seen: Vec<bool> = [Off, Starting, On, On, Off, Starting, On]
            .into_iter()
            .map(|s| rule.hide_now(s))
            .collect();
        assert_eq!(seen, [false, false, true, false, false, false, true]);
        // Without the setting, never.
        let mut off = TrayRule::new(false, false);
        assert!(![Off, Starting, On].into_iter().any(|s| off.hide_now(s)));
    }

    #[test]
    fn started_in_the_tray_the_window_shows_once_if_switching_on_waits() {
        // Go / no-go refuses or asks: shown, once.
        let mut rule = TrayRule::new(false, true);
        assert!(rule.setting(), "the tray is used");
        assert!(
            !rule.show_now(Off, false),
            "before the switch on is decided"
        );
        assert!(rule.show_now(Off, true));
        assert!(!rule.show_now(Off, true), "once");
        // Switched on: never, even when it's off and refused later (the window shows then by its own rule).
        let mut on = TrayRule::new(false, true);
        assert!(
            ![Off, Starting, On]
                .into_iter()
                .any(|s| on.show_now(s, false))
        );
        assert!(!on.show_now(Off, true));
        // Not started in the tray: never; and starting in it alone doesn't hide at each switch on.
        assert!(!TrayRule::new(true, false).show_now(Off, true));
        assert!(!TrayRule::new(false, true).hide_now(On));
        assert!(!TrayRule::new(false, false).setting());
    }

    #[test]
    fn already_on_at_the_first_frame_hides_too() {
        // `gui --on`: the engine may be On before the loading screen ends.
        assert!(TrayRule::new(true, false).hide_now(On));
    }

    #[test]
    fn the_dot_is_green_on_gray_off_and_the_worst_problem_over_both() {
        assert_eq!(color(On, Level::Green), Level::Green);
        for state in [Off, Starting, Stopping] {
            assert_eq!(color(state, Level::Green), Level::Gray, "{state:?}");
        }
        // A problem wins, Off or On.
        assert_eq!(color(Off, Level::Orange), Level::Orange);
        assert_eq!(color(On, Level::Red), Level::Red);
        assert_eq!(color(Off, Level::Yellow), Level::Yellow);
    }

    #[test]
    fn a_window_reopened_after_a_crash_while_on_stays_out_of_the_tray() {
        let mut rule = TrayRule::after_crash(true, true, On);
        assert!(!rule.hide_now(On));
        assert!(
            !rule.show_now(Off, true),
            "nothing waits for the start any more"
        );
        // A new switch on still sends it to the tray.
        assert!(!rule.hide_now(Off));
        assert!(rule.hide_now(On));
    }

    #[test]
    fn the_dot_says_a_window_crash_until_a_new_window_opens() {
        let w = crate::i18n::Words::english();
        let (home, view) = (Default::default(), Default::default());
        let (level, tip) = dot_shown(&w, Off, &home, &view, false);
        assert_eq!(level, Level::Gray);
        assert_eq!(tip, "SideStick: Off");
        let (level, tip) = dot_shown(&w, On, &home, &view, true);
        assert_eq!(level, Level::Orange);
        assert!(
            tip.contains("The window crashed but SideStick stays on"),
            "{tip}"
        );
        assert!(tip.chars().count() < 127, "{tip}");
        let (level, tip) = dot_shown(&w, On, &home, &view, false);
        assert_eq!(level, Level::Green);
        assert!(tip.starts_with("SideStick: On"), "{tip}");
    }

    #[test]
    fn the_dot_is_solid_inside_and_clear_outside() {
        let size = 32;
        let rgba = dot(size, [10, 20, 30]);
        assert_eq!(rgba.len(), (size * size * 4) as usize);
        let alpha = |x: u32, y: u32| rgba[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha(16, 16), 255, "center");
        assert_eq!(alpha(0, 0), 0, "corner");
        assert_eq!(&rgba[0..3], &[10, 20, 30]);
    }
}
