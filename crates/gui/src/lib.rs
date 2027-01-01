//! The SideStick GUI (DESIGN.md "GUI"). It only shows the engine's state and sends commands, through the
//! view-model ([`model`]); every word comes from the translation files ([`i18n`], [`wording`]). The engine runs
//! on its own thread, in the app: the GUI can never add input lag.

/// `eprintln!` that never panics: at a logoff the console may be gone, and `eprintln!` then panics (a panic in a
/// window's message handler ends the app on the spot: EDGE_CASES E5).
#[allow(unused_macros)]
macro_rules! eprint_safe {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), $($arg)*);
    }};
}
#[allow(unused_imports)]
pub(crate) use eprint_safe;

#[cfg(windows)]
mod action_editor;
pub mod add_list;
#[cfg(windows)]
mod addon_ask;
pub mod addon_ask_words;
#[cfg(windows)]
mod addon_list_ui;
pub mod addon_list_words;
pub mod addon_words;
#[cfg(windows)]
mod app_update_ui;
pub mod app_update_words;
#[cfg(windows)]
mod axis_editor;
pub mod axis_lines;
pub mod brightness_rule;
pub mod catalogue;
#[cfg(windows)]
mod catalogue_ui;
pub mod changelog;
#[cfg(windows)]
mod checkup_dialog;
pub mod checkup_words;
pub mod condition_form;
#[cfg(windows)]
mod conditions_editor;
#[cfg(windows)]
mod cycle_editor;
pub mod cycle_rows;
pub mod cycle_sync;
pub mod default_times;
#[cfg(windows)]
mod default_times_ui;
pub mod describe;
#[cfg(windows)]
mod device;
pub mod device_file;
#[cfg(windows)]
mod device_setup;
#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod doctor_window;
pub mod doctor_words;
pub mod first_run;
pub mod forget_words;
pub mod frame_trace;
pub mod game_lines;
pub mod game_states;
#[cfg(windows)]
mod game_states_ui;
#[cfg(windows)]
mod games_dialog;
#[cfg(windows)]
mod gpu_priority;
pub mod handover;
pub mod hold_record;
#[cfg(windows)]
mod home;
pub mod i18n;
#[cfg(windows)]
mod import_ties;
pub mod inherited_tint;
#[cfg(windows)]
mod input_field;
pub mod issues;
pub mod key_board;
#[cfg(windows)]
mod key_editor;
#[cfg(windows)]
pub mod key_layout;
pub mod key_lights;
pub mod launch;
#[cfg(windows)]
mod led_action_editor;
pub mod led_canvas;
#[cfg(windows)]
mod led_editor;
#[cfg(windows)]
mod led_share;
pub mod led_share_words;
pub mod led_steps;
#[cfg(windows)]
mod live;
pub mod live_lines;
pub mod loading;
pub mod look;
#[cfg(windows)]
mod macro_editor;
pub mod macro_record;
pub mod macro_steps;
pub mod macro_try;
#[cfg(windows)]
mod merge_dialog;
pub mod merge_form;
pub mod mode_follow;
pub mod mode_tree;
pub mod mode_walk;
pub mod model;
#[cfg(windows)]
mod modes;
pub mod new_action;
pub mod notifications;
pub mod number_zone;
#[cfg(any(windows, test))]
mod one_click;
pub mod opening;
#[cfg(windows)]
mod opening_ui;
pub mod own_axes_words;
pub mod own_form;
#[cfg(windows)]
mod pre_map_dialog;
pub mod pre_map_form;
pub mod premap_walk;
pub mod preset_undo;
pub mod quit_rule;
pub mod report_words;
#[cfg(windows)]
mod saturation_editor;
pub mod saturation_form;
#[cfg(windows)]
mod screen_editor;
pub mod screen_form;
pub mod screen_looks;
#[cfg(windows)]
mod screen_looks_ui;
#[cfg(windows)]
mod screen_picture;
pub mod set_axis_form;
#[cfg(windows)]
mod set_axis_ui;
#[cfg(windows)]
mod settings_ui;
pub mod setup_flow;
pub mod shared_words;
#[cfg(windows)]
mod shield;
#[cfg(windows)]
mod shutdown;
#[cfg(windows)]
mod signals_ui;
#[cfg(windows)]
pub mod single;
#[cfg(windows)]
mod slider;
#[cfg(windows)]
mod split_dialog;
pub mod split_form;
#[cfg(windows)]
mod stack_dialog;
pub mod stack_form;
#[cfg(windows)]
mod stepped_dialog;
pub mod stepped_form;
#[cfg(windows)]
mod steps_list;
pub mod target_form;
#[cfg(windows)]
mod target_ui;
#[cfg(windows)]
mod tell_apart;
pub mod tell_apart_words;
#[cfg(windows)]
mod theme;
#[cfg(windows)]
mod time_box;
#[cfg(windows)]
mod title_bar;
pub mod title_bar_rule;
pub mod toast_stack;
#[cfg(windows)]
mod tray;
pub mod tray_rule;
#[cfg(windows)]
mod trim_editor;
pub mod tutorial;
pub mod typed_form;
#[cfg(windows)]
mod typed_form_ui;
pub mod used_list;
pub mod value_form;
#[cfg(windows)]
mod value_ui;
pub mod wait_link;
#[cfg(windows)]
mod wait_link_ui;
#[cfg(windows)]
mod waiter_ui;
#[cfg(windows)]
mod walk_spots;
pub mod watch;
pub mod what_happened;
#[cfg(windows)]
mod which_device;
pub mod which_device_words;
#[cfg(windows)]
mod window;
pub mod wording;
#[cfg(windows)]
mod zone_bar;

#[cfg(windows)]
pub use window::{Ended, open};

/// Where the GUI's own lines go besides the console: the app's session log, handed over at the start
/// ([`set_log`]). Lines from threads the app doesn't see, as the tray dot's at Windows' session end (E5).
static LOG: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// The app's session log, for [`log`]. Later calls keep the first.
pub fn set_log(to: fn(&str)) {
    let _ = LOG.set(to);
}

/// What the app does at once when Windows ends the session (its end line, before the switch off: Windows may end the
/// process before the app's last step), handed over at the start. Later calls keep the first.
static SESSION_ENDING: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

pub fn set_session_ending(to: fn()) {
    let _ = SESSION_ENDING.set(to);
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn session_ending() {
    if let Some(to) = SESSION_ENDING.get() {
        to();
    }
}

/// A line in the session log only, never the console (the session's end: a console may be gone or blocked).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn log_file(text: &str) {
    if let Some(to) = LOG.get() {
        to(text);
    }
}

/// A line on the console and in the session log (once the app handed it over).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn log(text: &str) {
    // Never `eprintln!`: it panics when the console is gone (a logoff, EDGE_CASES E5).
    let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("{text}\n"));
    if let Some(to) = LOG.get() {
        to(text);
    }
}
