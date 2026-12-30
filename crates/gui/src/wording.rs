//! A notice in the user's words (DESIGN.md "Translation-ready"): a short title and a detail line, from the
//! translation files, and each level's word (DESIGN.md GUI "Levels"; its sign and color are the theme's).

use sidestick_core::game::addon::Refusal;
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;
use sidestick_core::notice::{Helper, Notice, RepeatHow, StopCause, Unreached};
use sidestick_core::setup::{AddonProblem, Change, HeldBy, Problem};

use crate::i18n::Words;

/// A level's short word, for the list of issues: "level.red", ….
pub fn level_word(w: &Words, level: Level) -> String {
    let key = match level {
        Level::Red => "level.red",
        Level::Orange => "level.orange",
        Level::Yellow => "level.yellow",
        Level::Blue => "level.blue",
        Level::Gray => "level.gray",
        Level::Green => "level.green",
    };
    w.get(key, &[])
}

/// The title and detail of a notice. `label`: a device's name.
pub fn word(w: &Words, notice: &Notice, label: &dyn Fn(DeviceId) -> String) -> (String, String) {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("notice.{key}"), args);
    match notice {
        Notice::DeviceOffline { device, grace } => {
            let d = label(*device);
            let s = grace.as_secs().to_string();
            (
                t("device_offline.title", &[("device", &d)]),
                t("device_offline.detail", &[("grace", &s)]),
            )
        }
        Notice::DeviceOnline { device, away } => {
            let d = label(*device);
            match away {
                Some(away) => {
                    let s = w.number(away.as_secs_f64(), 1);
                    (
                        t("device_back.title", &[("device", &d)]),
                        t("device_back.detail", &[("away", &s)]),
                    )
                }
                None => (t("device_online.title", &[("device", &d)]), String::new()),
            }
        }
        Notice::DeviceGone {
            device,
            grace,
            optional,
        } => {
            let d = label(*device);
            let s = grace.as_secs().to_string();
            let key = if *optional {
                "device_gone.detail_optional"
            } else {
                "device_gone.detail"
            };
            (
                t("device_gone.title", &[("device", &d)]),
                t(key, &[("grace", &s)]),
            )
        }
        Notice::AddonLost { game, why, .. } => {
            let key = match why {
                sidestick_core::notice::AddonLostWhy::Silent => "addon_lost.detail_silent",
                sidestick_core::notice::AddonLostWhy::Stopped => "addon_lost.detail_stopped",
                sidestick_core::notice::AddonLostWhy::NoData => "addon_lost.detail_no_data",
            };
            (
                t("addon_lost.title", &[("game", game)]),
                t(key, &[("game", game)]),
            )
        }
        // The doctor's words for the same problem (its row said it before the doctor kept to what it says Off).
        Notice::AddonTrouble {
            device, game, what, ..
        } => setup(
            w,
            &Problem::Addon {
                device: *device,
                game: game.clone(),
                what: what.clone(),
            },
            label,
        ),
        Notice::StuckInMode { mode, device } => {
            let d = label(*device);
            (
                t("stuck_in_mode.title", &[("mode", mode)]),
                t("stuck_in_mode.detail", &[("device", &d)]),
            )
        }
        Notice::ProfileSwitched { profile, exe } => (
            t("profile_switched.title", &[("profile", profile)]),
            t("profile_switched.detail", &[("exe", exe)]),
        ),
        Notice::HelperCrashed { helper, why } => (
            t(
                "helper_crashed.title",
                &[("helper", &helper_name(w, *helper))],
            ),
            why.clone(),
        ),
        // Never shown ([`Notice::shown`]: the session log only): no words of its own.
        Notice::DeviceReady { device, .. } => (label(*device), String::new()),
        Notice::PollingFallback { devices } => {
            let names: Vec<String> = devices.iter().map(|&d| label(d)).collect();
            (
                t("polling_fallback.title", &[]),
                t("polling_fallback.detail", &[("devices", &w.list(&names))]),
            )
        }
        Notice::Dropouts { device, times } => (
            t(
                "dropouts.title",
                &[("device", &label(*device)), ("n", &times.to_string())],
            ),
            t("dropouts.detail", &[]),
        ),
        Notice::Spikes {
            device,
            axis,
            count,
        } => (
            t(
                "spikes.title",
                &[
                    ("device", &label(*device)),
                    ("axis", &format!("{axis:?}")),
                    ("n", &w.number(f64::from(*count), 0)),
                ],
            ),
            t("spikes.detail", &[]),
        ),
        Notice::GameInFront { game } => {
            (t("game_in_front.title", &[("game", game)]), String::new())
        }
        Notice::GameLostFocus {
            game,
            macros_stopped,
        } => (
            t("game_lost_focus.title", &[("game", game)]),
            if *macros_stopped {
                t("game_lost_focus.macros_stopped", &[])
            } else {
                String::new()
            },
        ),
        Notice::ModesChanged { modes, game_state } => {
            let modes = modes.join(" + ");
            let title = match game_state {
                // The game state's config in charge (IDEAS.md "The game state layer"): a seat change says so.
                Some(config) => t(
                    "modes_changed.with_game_state",
                    &[("modes", &modes), ("game_state", config)],
                ),
                None => t("modes_changed.title", &[("modes", &modes)]),
            };
            (title, String::new())
        }
        Notice::MacroRepeating { name, how } => {
            let detail = match how {
                RepeatHow::UntilPressedAgain => t("macro_repeating.until_pressed_again", &[]),
                RepeatHow::WhileHeld => t("macro_repeating.while_held", &[]),
                RepeatHow::Times(n) => w.count(
                    "notice.macro_repeating.times",
                    usize::try_from(*n).unwrap_or(usize::MAX),
                    &[],
                ),
            };
            (t("macro_repeating.title", &[("name", name)]), detail)
        }
        Notice::MacroStoppedRepeating { name } => (
            t("macro_stopped_repeating.title", &[("name", name)]),
            String::new(),
        ),
        Notice::HoldKeyReady { key } => (
            t("hold_key_ready.title", &[("key", key)]),
            t("hold_key_ready.detail", &[("key", key)]),
        ),
        // A wrong setting's `why` comes in the CLI's English: shown as the detail.
        Notice::HoldKeyTaken { key, why } => (
            t("hold_key_taken.title", &[("key", key)]),
            why.clone()
                .unwrap_or_else(|| t("hold_key_taken.detail", &[])),
        ),
        Notice::LiveEditRefused { vjoy } => {
            let list: Vec<String> = vjoy.iter().map(u8::to_string).collect();
            (
                t("live_edit_refused.title", &[]),
                t("live_edit_refused.detail", &[("list", &w.list(&list))]),
            )
        }
        // `why` comes worded by the controller (English, with where it was): shown as the detail.
        Notice::EditRefused { why } => (t("edit_refused.title", &[]), why.clone()),
        Notice::SetupOpen => (t("setup_open.title", &[]), t("setup_open.detail", &[])),
        Notice::OnWithWarnings { count } => (
            w.count("notice.on_with_warnings.title", *count, &[]),
            t("on_with_warnings.detail", &[]),
        ),
        Notice::Setup {
            problem, change, ..
        } => {
            let (title, detail) = setup(w, problem, label);
            match change {
                // "vJoy: fixed", the finding's old title as its detail, drawn struck through ([`crate::notifications::Entry::struck`]).
                // A wait's end has its own words: "vJoy is ready".
                // A device's "back" said by the doctor while Off: the engine's words (the bell's, like its "back" On).
                Change::Fixed => match (problem, wait_done(problem)) {
                    (sidestick_core::setup::Problem::DeviceOffline { device, .. }, _) => (
                        t("device_back.title", &[("device", &label(*device))]),
                        title,
                    ),
                    (_, Some(done)) => (w.get(done, &[]), title),
                    (_, None) => {
                        let group =
                            crate::doctor_words::group_name(w, sidestick_doctor::group_of(problem));
                        (w.get("setup.fixed", &[("group", &group)]), title)
                    }
                },
                Change::Found | Change::Worse | Change::Better => (title, detail),
            }
        }
        Notice::WindowCrashed { .. } => (
            t("window_crashed.title", &[]),
            t("window_crashed.detail", &[]),
        ),
        Notice::ProfileExported { name, file } => (
            t("profile_exported.title", &[("name", name)]),
            t("profile_exported.detail", &[("file", file)]),
        ),
        Notice::NotCopied => (t("not_copied.title", &[]), t("not_copied.detail", &[])),
        Notice::HidHideDidntOpen => (
            t("hidhide_didnt_open.title", &[]),
            t("hidhide_didnt_open.detail", &[]),
        ),
        Notice::GuideDidntOpen => (
            t("guide_didnt_open.title", &[]),
            t("guide_didnt_open.detail", &[]),
        ),
        Notice::DeviceForgotten { name, copy } => (
            t("device_forgotten.title", &[("name", name)]),
            t("device_forgotten.copy", &[("folder", copy)]),
        ),
        Notice::ProfileDeleted { name, exported } => (
            t("profile_deleted.title", &[("name", name)]),
            if let Some(zip) = exported {
                t("profile_deleted.exported", &[("file", zip)])
            } else {
                String::new()
            },
        ),
        Notice::ProfileImported { name, missing } => {
            let list: Vec<String> = missing.iter().map(|n| format!("\"{n}\"")).collect();
            (
                t("profile_imported.title", &[("name", name)]),
                match list.is_empty() {
                    true => t("profile_imported.all_here", &[]),
                    false => w.count(
                        "profile_imported.missing",
                        list.len(),
                        &[("list", &w.list(&list))],
                    ),
                },
            )
        }
        Notice::SetupBackedUp { file } => (
            t("setup_backed_up.title", &[]),
            t("setup_backed_up.detail", &[("file", file)]),
        ),
        Notice::SetupRestored { backup, left_out } => {
            let said = match backup {
                Some(b) => t("setup_restored.detail", &[("file", b)]),
                None => t("setup_restored.nothing_before", &[]),
            };
            let detail = match left_out.is_empty() {
                true => said,
                false => {
                    let names = left_out.join(", ");
                    let more = t("setup_restored.left_out", &[("names", &names)]);
                    format!("{said} {more}")
                }
            };
            (t("setup_restored.title", &[]), detail)
        }
        Notice::RestoreFailed { why } => (
            t("restore_failed.title", &[]),
            t("restore_failed.detail", &[("why", why)]),
        ),
        Notice::AppUpdated { version } => (
            t("app_updated.title", &[("version", version)]),
            String::new(),
        ),
        Notice::AppNotUpdated { version, why } => (
            t("app_not_updated.title", &[("version", version)]),
            crate::app_update_words::why_not(w, why),
        ),
        Notice::AddonPlaced {
            name, version, how, ..
        } => (
            crate::addon_ask_words::done(w, name, version.as_deref(), *how),
            t("addon_placed.detail", &[]),
        ),
        Notice::AddonRemoved { name } => (
            t("addon_removed.title", &[("name", name)]),
            t("addon_removed.detail", &[]),
        ),
        Notice::AddonNotRemoved {
            name,
            gone,
            left,
            why,
        } => (
            t("addon_not_removed.title", &[("name", name)]),
            match gone {
                0 => t("addon_not_removed.detail", &[("why", why)]),
                _ => t(
                    "addon_not_removed.part",
                    &[
                        ("gone", &gone.to_string()),
                        ("left", &left.to_string()),
                        ("why", why),
                    ],
                ),
            },
        ),
        Notice::AddonNotPlaced { why } => (
            t("addon_not_placed.title", &[]),
            t("addon_not_placed.detail", &[("why", why)]),
        ),
        Notice::ConditionsBroken { names } => {
            let list: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
            (
                t("conditions_broken.title", &[]),
                t("conditions_broken.detail", &[("list", &w.list(&list))]),
            )
        }
        // Each with the axis it was on: "Zone "toto" removed from VPC VMAX Prime Throttle".
        Notice::ZonesDropped { zones } => {
            let list: Vec<String> = (zones.iter())
                .map(|z| {
                    let on = match &z.on {
                        sidestick_core::notice::ZoneOn::Device(d) => label(*d),
                        sidestick_core::notice::ZoneOn::Made(m) => m.clone(),
                    };
                    t("zones_dropped.zone", &[("name", &z.name), ("on", &on)])
                })
                .collect();
            (
                w.count(
                    "notice.zones_dropped.title",
                    zones.len(),
                    &[("list", &w.list(&list))],
                ),
                w.count("notice.zones_dropped.detail", zones.len(), &[]),
            )
        }
        // `what` comes worded by the device code (English): shown as the detail.
        Notice::DeviceLayoutChanged { device, what } => {
            let d = label(*device);
            (
                t("device_layout_changed.title", &[("device", &d)]),
                what.clone(),
            )
        }
        Notice::DeviceReopened { device } => {
            let d = label(*device);
            (
                t("device_reopened.title", &[("device", &d)]),
                t("device_reopened.detail", &[]),
            )
        }
        Notice::DeviceUsbIdChanged {
            device,
            old_pid,
            new_pid,
        } => {
            let d = label(*device);
            let (old, new) = (format!("{old_pid:04X}"), format!("{new_pid:04X}"));
            (
                t("device_usb_id_changed.title", &[("device", &d)]),
                t(
                    "device_usb_id_changed.detail",
                    &[("old", &old), ("new", &new)],
                ),
            )
        }
        // H4: the place's name is kept, so it's the one said. Never "back in its place": a place
        // only knows its last unit, never the one arriving.
        Notice::DeviceUnit {
            device,
            took_place,
            restored,
        } => {
            let d = label(*device);
            let key = match (took_place, restored) {
                (true, false) => "device_unit_took_place",
                (true, true) => "device_unit_back_in_place",
                (false, _) => "device_unit_restored",
            };
            (
                t(&format!("{key}.title"), &[("device", &d)]),
                t(&format!("{key}.detail"), &[("device", &d)]),
            )
        }
        Notice::DeviceOtherPort { device } => (
            t("device_other_port.title", &[("device", &label(*device))]),
            t("device_other_port.detail", &[]),
        ),
        Notice::DeviceToConfirm { device, .. } => (
            t("device_to_confirm.title", &[("device", &label(*device))]),
            t("device_to_confirm.detail", &[]),
        ),
        Notice::BindingsUnreadable { kept, error, .. } => {
            let title = match kept {
                true => "bindings_unreadable.title",
                false => "bindings_unreadable.title_none",
            };
            let detail = match toml_mistake(error) {
                Some((line, why)) => t(
                    "bindings_unreadable.detail",
                    &[("line", line), ("why", why)],
                ),
                None => error.clone(),
            };
            (t(title, &[]), detail)
        }
        Notice::BindingsReadAgain => (t("bindings_read_again.title", &[]), String::new()),
        Notice::BindingsNotSaved { error } => (t("bindings_not_saved.title", &[]), error.clone()),
        Notice::TwinsNotMoved { file, error } => (
            t("twins_not_moved.title", &[("file", file)]),
            t(
                "twins_not_moved.detail",
                &[("file", file), ("error", error)],
            ),
        ),
        Notice::SettingsUnreadable { error } => {
            (t("settings_unreadable.title", &[]), error.clone())
        }
        // The cause worded here, the engine's English detail left for the log and a report (DESIGN.md "The doctor"
        // point 9, step 5).
        Notice::RunStopped { cause, .. } => (t("run_stopped.title", &[]), stop_cause(w, *cause)),
        Notice::LedsUnreachable { device, why } => {
            let d = label(*device);
            let key = match why {
                Unreached::NotFound => "leds_unreachable",
                Unreached::Ambiguous => "leds_ambiguous",
            };
            (
                t(&format!("{key}.title"), &[("device", &d)]),
                t(&format!("{key}.detail"), &[]),
            )
        }
    }
}

/// A helper's name: "Device listing".
fn helper_name(w: &Words, helper: Helper) -> String {
    let key = match helper {
        Helper::FocusWatcher => "focus_watcher",
        Helper::DeviceListing => "device_listing",
        Helper::Leds => "leds",
        Helper::Controller => "controller",
    };
    w.get(&format!("notice.helper.{key}"), &[])
}

/// Why `run` stopped by itself, then what to try: one short sentence each (DESIGN.md "The doctor" point 9, step 5;
/// the "What happened" block says the same).
pub fn stop_cause(w: &Words, cause: StopCause) -> String {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("notice.run_stopped.{key}"), args);
    match cause {
        StopCause::HelperTwice(_) => t("helper_twice", &[]),
        StopCause::VJoyWrite => t("vjoy_write", &[]),
        StopCause::WindowCrashes => t("window_crashes", &[]),
        StopCause::WindowWontOpen => t("window_wont_open", &[]),
    }
}

/// The last session's finding: its title, then one short sentence per known cause and what to try (DESIGN.md "The
/// doctor" point 9, step 5); the "What happened" block says the same.
pub fn last_session(w: &Words, s: &sidestick_core::setup::LastSession) -> (String, String) {
    use sidestick_core::setup::LastEnd;
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("setup.{key}"), args);
    let cause = |c: Option<StopCause>| match c {
        Some(c) => stop_cause(w, c),
        None => t("last_session.unknown", &[]),
    };
    match s.end {
        LastEnd::Crashed { cause: c, more } => {
            let mut detail = cause(c);
            if more > 0 {
                detail.push(' ');
                detail.push_str(&w.count("setup.last_session.more", more, &[]));
            }
            (t("last_session.crashed", &[]), detail)
        }
        LastEnd::Stopped(c) => (t("last_session.stopped", &[]), cause(c)),
        LastEnd::EndedBadly => (
            t("last_session.ended_badly", &[]),
            t("last_session.ended_badly_detail", &[]),
        ),
    }
}

/// A doctor's finding: its title and detail (DESIGN.md "The doctor"; the same words go on its card in the window).
pub fn setup(w: &Words, problem: &Problem, label: &dyn Fn(DeviceId) -> String) -> (String, String) {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("setup.{key}"), args);
    let pair = |key: &str, args: &[(&str, &str)]| {
        (
            t(&format!("{key}.title"), args),
            t(&format!("{key}.detail"), args),
        )
    };
    let version = |v: u16| format!("{}.{}.{}", v >> 8, (v >> 4) & 0xF, v & 0xF);
    match problem {
        Problem::VjoyMissing => pair("vjoy_missing", &[]),
        Problem::VjoyDisabled => pair("vjoy_disabled", &[]),
        Problem::VjoyMismatch { dll, driver } => pair(
            "vjoy_mismatch",
            &[("dll", &version(*dll)), ("driver", &version(*driver))],
        ),
        Problem::VjoyLegacy { driver } => pair("vjoy_legacy", &[("driver", &version(*driver))]),
        Problem::VjoyChanging => pair("vjoy_changing", &[]),
        Problem::VjoyNoAnswer => pair("vjoy_no_answer", &[]),
        Problem::HidHideNoAnswer => pair("hidhide_no_answer", &[]),
        Problem::DevicesUnlisted => pair("devices_unlisted", &[]),
        Problem::DevicesNoAnswer => pair("devices_no_answer", &[]),
        // Used and named, "close it"; used and unnamed, which
        // programs it may be; not used, yellow, "better close it".
        Problem::VjoyHeld {
            device,
            holder,
            used,
        } => {
            let who = (holder.program.clone()).unwrap_or_else(|| t("vjoy_held.someone", &[]));
            let title = t(
                "vjoy_held.title",
                &[("who", &who), ("vjoy", &device.0.to_string())],
            );
            let detail = match (used, &holder.program) {
                (false, _) => t("vjoy_held.unused", &[]),
                (true, Some(_)) => t("vjoy_held.detail", &[]),
                (true, None) => t("vjoy_held.unknown", &[]),
            };
            (title, detail)
        }
        Problem::VjoyDeviceMissing { device } => {
            pair("vjoy_device_missing", &[("vjoy", &device.0.to_string())])
        }
        Problem::VjoyTooSmall {
            device,
            axes,
            buttons,
            hats,
        } => {
            let mut needs = Vec::new();
            if !axes.is_empty() {
                let names: Vec<&str> = (axes.iter())
                    .map(|&a| sidestick_core::config::axis_name(a))
                    .collect();
                needs.push(t("vjoy_too_small.axes", &[("list", &w.list(&names))]));
            }
            if let Some(b) = buttons {
                needs.push(w.count("setup.vjoy_too_small.buttons", usize::from(*b), &[]));
            }
            if let Some(h) = hats {
                needs.push(w.count("setup.vjoy_too_small.hats", usize::from(*h), &[]));
            }
            let vjoy = device.0.to_string();
            (
                t("vjoy_too_small.title", &[("vjoy", &vjoy)]),
                t("vjoy_too_small.detail", &[("list", &w.list(&needs))]),
            )
        }
        Problem::HidHideStillOpen => pair("hidhide_still_open", &[]),
        Problem::HidHideMissing => pair("hidhide_missing", &[]),
        Problem::HidHideStopped => pair("hidhide_stopped", &[]),
        Problem::NotWhitelisted { blocking } => (
            t("not_whitelisted.title", &[]),
            match blocking {
                true => t("not_whitelisted.blocking", &[]),
                false => t("not_whitelisted.later", &[]),
            },
        ),
        Problem::HiddenFromUs { device } => pair("hidden_from_us", &[("device", &label(*device))]),
        Problem::NotHidden { device } => pair("not_hidden", &[("device", &label(*device))]),
        Problem::HidHideOff { devices } => (
            t("hidhide_off.title", &[]),
            w.count("setup.hidhide_off.detail", *devices, &[]),
        ),
        Problem::DevicesOutOfSight { devices } => (
            w.count("setup.devices_out_of_sight.title", *devices, &[]),
            w.count("setup.devices_out_of_sight.detail", *devices, &[]),
        ),
        Problem::HidHideUnreadable => pair("hidhide_unreadable", &[]),
        Problem::HidHideBusy => pair("hidhide_busy", &[]),
        Problem::DevicesArriving => pair("devices_arriving", &[]),
        // Optional: a gray note, "{device}: optional, not plugged in".
        // One like it is plugged in: the notice's own words, the question is on its card.
        Problem::DeviceOffline {
            device,
            doubt: true,
            ..
        } => (
            w.get(
                "notice.device_to_confirm.title",
                &[("device", &label(*device))],
            ),
            w.get("notice.device_to_confirm.detail", &[]),
        ),
        Problem::DeviceOffline {
            device, required, ..
        } => match required {
            true => (
                t("device_offline.title", &[("device", &label(*device))]),
                t("device_offline.detail", &[]),
            ),
            false => (
                t(
                    "device_offline.optional_title",
                    &[("device", &label(*device))],
                ),
                t("device_offline.optional", &[]),
            ),
        },
        Problem::DeviceBusy { device, by, .. } => {
            let device = label(*device);
            let device = [("device", device.as_str())];
            match by {
                HeldBy::Logitech => (
                    t("device_busy.logitech_title", &device),
                    t("device_busy.logitech", &[]),
                ),
                HeldBy::Other => (
                    t("device_busy.title", &device),
                    t("device_busy.detail", &[]),
                ),
            }
        }
        // Full keys, for the i18n scan.
        Problem::WaitsKeepComing { wait, times, secs } => {
            use sidestick_core::setup::Wait;
            let (title, title_secs, detail) = match wait {
                Wait::VjoyNoAnswer => (
                    "setup.waits_kept.vjoy_no_answer.title",
                    "setup.waits_kept.vjoy_no_answer.title_secs",
                    "setup.waits_kept.vjoy_no_answer.detail",
                ),
                Wait::HidHideNoAnswer => (
                    "setup.waits_kept.hidhide_no_answer.title",
                    "setup.waits_kept.hidhide_no_answer.title_secs",
                    "setup.waits_kept.hidhide_no_answer.detail",
                ),
                Wait::DevicesUnlisted => (
                    "setup.waits_kept.devices_unlisted.title",
                    "setup.waits_kept.devices_unlisted.title_secs",
                    "setup.waits_kept.devices_unlisted.detail",
                ),
                Wait::DevicesNoAnswer => (
                    "setup.waits_kept.devices_no_answer.title",
                    "setup.waits_kept.devices_no_answer.title_secs",
                    "setup.waits_kept.devices_no_answer.detail",
                ),
            };
            // The count or the seconds, whichever crossed: "0 s in all" says nothing.
            let n = usize::try_from(*times).unwrap_or(usize::MAX);
            let title = if *times >= Wait::TIMES {
                w.count(title, n, &[])
            } else {
                w.get(title_secs, &[("secs", &secs.to_string())])
            };
            (title, w.get(detail, &[]))
        }
        Problem::Dropouts { device, times } => (
            t(
                "dropouts.title",
                &[("device", &label(*device)), ("n", &times.to_string())],
            ),
            t("dropouts.detail", &[]),
        ),
        // "No LED control until then" only for a brand whose LEDs we drive.
        Problem::IdenticalDevices {
            product,
            count,
            leds,
            ..
        } => {
            let n = w.number(*count as f64, 0);
            let (title, detail) = pair("identical", &[("n", &n), ("product", product)]);
            match leds {
                true => (title, format!("{detail} {}", t("identical.no_leds", &[]))),
                false => (title, detail),
            }
        }
        Problem::AxesToCalibrate { devices } | Problem::LedsToSetUp { devices } => {
            let key = match problem {
                Problem::AxesToCalibrate { .. } => "axes_to_calibrate",
                _ => "leds_to_set_up",
            };
            let names: Vec<String> = devices.iter().map(|d| label(*d)).collect();
            let n = devices.len();
            (
                w.count(
                    &format!("setup.{key}.title"),
                    n,
                    &[("devices", &w.list(&names))],
                ),
                w.count(&format!("setup.{key}.detail"), n, &[]),
            )
        }
        Problem::LedStandard { product } => pair("led_standard", &[("product", product)]),
        // Once asked, the card calms to a note, same title.
        Problem::LedUnknown { product, ask, .. } => match ask {
            true => pair("led_unknown", &[("product", product)]),
            false => (
                t("led_unknown.title", &[("product", product)]),
                t("led_unknown.asked", &[]),
            ),
        },
        Problem::LedVendorTool { program } => pair("led_vendor_tool", &[("program", program)]),
        Problem::AppElevated => pair("app_elevated", &[]),
        Problem::Addon { game, what, .. } => {
            let g = &[("game", game.as_str())];
            match what {
                AddonProblem::Waits => pair("addon_waits", g),
                AddonProblem::Restarting => pair("addon_restarting", g),
                AddonProblem::Stopped => pair("addon_stopped", g),
                AddonProblem::NotWhileAdmin => pair("addon_admin", g),
                AddonProblem::CantStart => pair("addon_cant_start", g),
                AddonProblem::NeedsFile { file, trouble } => pair(
                    match trouble {
                        sidestick_core::game::addon::FileTrouble::NotFound => "addon_needs_file",
                        sidestick_core::game::addon::FileTrouble::WontLoad => {
                            "addon_cant_load_file"
                        }
                    },
                    &[("game", game.as_str()), ("file", file.as_str())],
                ),
                AddonProblem::FileWarning { file, warning } => {
                    use sidestick_core::game::addon::{FileTrouble, FileWarning};
                    let key = match warning {
                        FileWarning::PickGone => "addon_pick_gone",
                        FileWarning::Last(FileTrouble::NotFound) => "addon_last_not_found",
                        FileWarning::Last(FileTrouble::WontLoad) => "addon_last_cant_load",
                    };
                    pair(key, &[("game", game.as_str()), ("file", file.as_str())])
                }
                AddonProblem::OtherVersion { theirs } => {
                    match *theirs < sidestick_core::game::link::VERSION {
                        true => pair("addon_too_old", g),
                        false => pair("addon_too_new", g),
                    }
                }
                AddonProblem::NoData => pair("addon_no_data", g),
                AddonProblem::Missing(names) => {
                    let quoted: Vec<String> = names.iter().map(|n| format!("\"{n}\"")).collect();
                    (
                        w.count("setup.addon_missing.title", names.len(), g),
                        t("addon_missing.detail", &[("names", &w.list(&quoted))]),
                    )
                }
            }
        }
        Problem::AddonFolder { folder, why } => (
            t("addon_folder.title", &[("folder", folder)]),
            match why {
                Refusal::Unreadable(why) => t("addon_folder.unreadable", &[("why", why)]),
                Refusal::NotOurs(s) => t("addon_folder.not_ours", &[("signature", s)]),
                Refusal::Twice(s) => t("addon_folder.twice", &[("signature", s)]),
            },
        ),
        Problem::GameElevated { game, sure } => (
            t("game_elevated.title", &[("game", game)]),
            match sure {
                true => t("game_elevated.sure", &[]),
                false => t("game_elevated.maybe", &[]),
            },
        ),
        Problem::LastSession(s) => last_session(w, s),
        Problem::CheckupNotRun => pair("checkup_not_run", &[]),
        Problem::CheckupLater => pair("checkup_later", &[]),
        Problem::SlowReports { device, hz } => pair(
            "slow_reports",
            &[("device", &label(*device)), ("hz", &hz.to_string())],
        ),
        Problem::NotSignaling { device } => pair("not_signaling", &[("device", &label(*device))]),
        Problem::Noisier {
            device,
            axis,
            tenths,
        } => pair(
            "noisier",
            &[
                ("device", &label(*device)),
                ("axis", &crate::describe::axis(w, *axis)),
                ("times", &w.number(f64::from(*tenths) / 10.0, 1)),
            ],
        ),
        Problem::VjoyNoReadBack { device } => {
            pair("vjoy_no_read_back", &[("n", &device.0.to_string())])
        }
        Problem::VjoyCalibrated { device } => {
            pair("vjoy_calibrated", &[("n", &device.0.to_string())])
        }
        Problem::SlowDeviceList { ms } => pair(
            "slow_device_list",
            &[("s", &w.number(f64::from(*ms) / 1000.0, 1))],
        ),
    }
}

/// The numbers while On, one short line for the footer and the tray dot's
/// hover: "330 updates/s · think 0.03 ms · CPU 2.7 % · 212 MB"; the rate alone before the first second.
pub fn numbers(w: &Words, rate: f64, numbers: Option<crate::model::Numbers>) -> String {
    let rate = w.number(rate, 0);
    let Some(n) = numbers else {
        return w.get("home.rate", &[("rate", &rate)]);
    };
    let think = n.thinking_ms.map_or("-".to_string(), |ms| w.number(ms, 2));
    w.get(
        "status.numbers",
        &[
            ("rate", &rate),
            ("think", &think),
            ("cpu", &w.number(n.cpu, 1)),
            ("memory", &w.number(n.memory_mb, 0)),
        ],
    )
}

/// A wait's end words' key, for the findings that are waits ([`Notice::waits`]).
fn wait_done(problem: &sidestick_core::setup::Problem) -> Option<&'static str> {
    use sidestick_core::setup::Problem as P;
    Some(match problem {
        P::VjoyChanging => "setup.done.vjoy_changing",
        P::VjoyNoAnswer => "setup.done.vjoy_no_answer",
        P::HidHideNoAnswer => "setup.done.hidhide_no_answer",
        P::DevicesUnlisted => "setup.done.devices_unlisted",
        P::DevicesNoAnswer => "setup.done.devices_no_answer",
        // Its device's name in it: `word` says it.
        P::DeviceOffline { .. } => "notice.device_back.title",
        _ => return None,
    })
}

/// A card's word for a device another program holds (its key in the translation files).
pub fn held_word(by: HeldBy) -> &'static str {
    match by {
        HeldBy::Logitech => "home.held_logitech",
        HeldBy::Other => "home.held_other",
    }
}

/// What to do about it, on the card.
pub fn held_fix(by: HeldBy) -> &'static str {
    match by {
        HeldBy::Logitech => "home.held_fix_logitech",
        HeldBy::Other => "home.held_fix_other",
    }
}

/// A TOML mistake's line and its reason, out of the parser's own message (its first line places it, its last one says why; between them the
/// text drawn in a fixed-width font, no good in a toast). None: another message, shown whole.
fn toml_mistake(error: &str) -> Option<(&str, &str)> {
    let (_, at) = error.split_once("TOML parse error at line ")?;
    let line = at.split(',').next()?;
    let why = at.lines().rfind(|l| !l.trim().is_empty())?;
    line.parse::<u32>().ok()?;
    Some((line, why))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_toml_mistake_is_its_line_and_why() {
        let e = "D:\\x\\bindings.toml:\nTOML parse error at line 5, column 5\n  |\n5 | oops\n  |     ^\nkey with no value, expected `=`\n";
        assert_eq!(
            super::toml_mistake(e),
            Some(("5", "key with no value, expected `=`"))
        );
        assert_eq!(super::toml_mistake("can't read it: locked"), None);
    }

    use std::time::Duration;

    use sidestick_core::notice::Unreached;
    use uuid::Uuid;

    use super::*;

    fn every_notice() -> Vec<Notice> {
        let d = DeviceId(Uuid::from_u128(1));
        let s = Duration::from_secs(9);
        vec![
            Notice::DeviceOffline {
                device: d,
                grace: s,
            },
            Notice::DeviceOnline {
                device: d,
                away: Some(s),
            },
            Notice::DeviceOnline {
                device: d,
                away: None,
            },
            Notice::DeviceGone {
                device: d,
                grace: s,
                optional: false,
            },
            Notice::DeviceGone {
                device: d,
                grace: s,
                optional: true,
            },
            Notice::StuckInMode {
                mode: "Combat".into(),
                device: d,
            },
            Notice::ProfileSwitched {
                profile: "SC".into(),
                exe: "StarCitizen.exe".into(),
            },
            Notice::HelperCrashed {
                helper: Helper::Leds,
                why: "crashed".into(),
            },
            Notice::HelperCrashed {
                helper: Helper::FocusWatcher,
                why: "crashed".into(),
            },
            Notice::HelperCrashed {
                helper: Helper::DeviceListing,
                why: "crashed".into(),
            },
            Notice::HelperCrashed {
                helper: Helper::Controller,
                why: "crashed".into(),
            },
            Notice::DeviceReady {
                device: d,
                waited: s,
                only_zeros: true,
            },
            Notice::DeviceReady {
                device: d,
                waited: s,
                only_zeros: false,
            },
            Notice::PollingFallback { devices: vec![d] },
            Notice::Dropouts {
                device: d,
                times: 3,
            },
            Notice::Spikes {
                device: d,
                axis: sidestick_core::input::Axis::Ry,
                count: 3,
            },
            Notice::GameInFront { game: "SC".into() },
            Notice::GameLostFocus {
                game: "SC".into(),
                macros_stopped: true,
            },
            Notice::ModesChanged {
                modes: vec!["Combat".into()],
                game_state: None,
            },
            Notice::MacroRepeating {
                name: "m".into(),
                how: RepeatHow::UntilPressedAgain,
            },
            Notice::MacroRepeating {
                name: "m".into(),
                how: RepeatHow::WhileHeld,
            },
            Notice::MacroRepeating {
                name: "m".into(),
                how: RepeatHow::Times(3),
            },
            Notice::MacroStoppedRepeating { name: "m".into() },
            Notice::LiveEditRefused { vjoy: vec![3] },
            Notice::EditRefused { why: "x".into() },
            Notice::SetupOpen,
            Notice::OnWithWarnings { count: 2 },
            Notice::WindowCrashed { file: None },
            Notice::NotCopied,
            Notice::HidHideDidntOpen,
            Notice::GuideDidntOpen,
            Notice::ProfileExported {
                name: "p".into(),
                file: "p_2026.toml".into(),
            },
            Notice::DeviceForgotten {
                name: "d".into(),
                copy: "deleted\\d".into(),
            },
            Notice::ProfileDeleted {
                name: "p".into(),
                exported: Some("p.sidestick.toml".into()),
            },
            Notice::ProfileImported {
                name: "p".into(),
                missing: vec!["LEFT".into()],
            },
            Notice::ProfileImported {
                name: "p".into(),
                missing: vec![],
            },
            Notice::SetupBackedUp {
                file: "g.zip".into(),
            },
            Notice::SetupRestored {
                backup: Some("g.zip".into()),
                left_out: vec!["tools/x.exe".into()],
            },
            Notice::SetupRestored {
                backup: None,
                left_out: vec![],
            },
            Notice::RestoreFailed { why: "x".into() },
            Notice::AppUpdated {
                version: "0.9.2".into(),
            },
            Notice::AppNotUpdated {
                version: "0.9.2".into(),
                why: sidestick_core::app_update::Trouble::StillRunning,
            },
            Notice::AddonRemoved {
                name: "MSFS".into(),
            },
            Notice::AddonPlaced {
                signature: "msfs".into(),
                name: "MSFS".into(),
                version: Some("1.0".into()),
                how: None,
            },
            Notice::AddonNotRemoved {
                name: "MSFS".into(),
                gone: 0,
                left: 1,
                why: "x".into(),
            },
            Notice::AddonNotRemoved {
                name: "MSFS".into(),
                gone: 1,
                left: 1,
                why: "x".into(),
            },
            Notice::AddonNotPlaced { why: "x".into() },
            Notice::ConditionsBroken {
                names: vec!["Hard".into()],
            },
            Notice::ZonesDropped {
                zones: vec![sidestick_core::notice::DroppedZone {
                    name: "Hard".into(),
                    on: sidestick_core::notice::ZoneOn::Device(d),
                }],
            },
            Notice::DeviceLayoutChanged {
                device: d,
                what: "x".into(),
            },
            Notice::DeviceReopened { device: d },
            Notice::DeviceUsbIdChanged {
                device: d,
                old_pid: 0x40D7,
                new_pid: 0x40D8,
            },
            Notice::DeviceToConfirm {
                device: d,
                candidates: vec!["x".into()],
            },
            Notice::DeviceUnit {
                device: d,
                took_place: true,
                restored: false,
            },
            Notice::DeviceUnit {
                device: d,
                took_place: true,
                restored: true,
            },
            Notice::DeviceUnit {
                device: d,
                took_place: false,
                restored: true,
            },
            Notice::DeviceOtherPort { device: d },
            Notice::BindingsUnreadable {
                file: "bindings.toml".into(),
                kept: true,
                error: "e".into(),
            },
            Notice::BindingsUnreadable {
                file: "bindings.toml".into(),
                kept: false,
                error: "TOML parse error at line 5, column 5\n  |\n5 | oops\n  |     ^\nwhy\n"
                    .into(),
            },
            Notice::BindingsReadAgain,
            Notice::BindingsNotSaved { error: "e".into() },
            Notice::TwinsNotMoved {
                file: "health.toml".into(),
                error: "e".into(),
            },
            Notice::LedsUnreachable {
                device: d,
                why: Unreached::NotFound,
            },
            Notice::LedsUnreachable {
                device: d,
                why: Unreached::Ambiguous,
            },
        ]
        .into_iter()
        .chain(StopCause::ALL.map(|cause| Notice::RunStopped {
            cause,
            detail: "w".into(),
        }))
        .chain(every_problem().into_iter().flat_map(|problem| {
            [Change::Found, Change::Fixed].map(|change| Notice::Setup {
                check: sidestick_core::check::Check::VjoyInstalled,
                problem: problem.clone(),
                level: Level::Red,
                change,
            })
        }))
        .collect()
    }

    fn every_problem() -> Vec<Problem> {
        use sidestick_core::setup::{LastEnd, LastSession};
        let last = |end| Problem::LastSession(LastSession { end, seen: false });
        let d = DeviceId(Uuid::from_u128(1));
        let v = sidestick_core::output::VJoyId(2);
        let holder = |program: Option<&str>| sidestick_core::setup::Holder {
            pid: Some(4),
            program: program.map(String::from),
        };
        let p = || "VPC WarBRD".to_string();
        let kept = |wait, times| Problem::WaitsKeepComing {
            wait,
            times,
            secs: 4,
        };
        vec![
            kept(sidestick_core::setup::Wait::VjoyNoAnswer, 1),
            kept(sidestick_core::setup::Wait::HidHideNoAnswer, 3),
            kept(sidestick_core::setup::Wait::DevicesUnlisted, 3),
            kept(sidestick_core::setup::Wait::DevicesNoAnswer, 5),
            Problem::VjoyMissing,
            Problem::VjoyDisabled,
            Problem::VjoyMismatch {
                dll: 0x222,
                driver: 0x219,
            },
            Problem::VjoyLegacy { driver: 0x219 },
            Problem::VjoyChanging,
            Problem::VjoyNoAnswer,
            Problem::HidHideNoAnswer,
            Problem::DevicesUnlisted,
            Problem::DevicesNoAnswer,
            Problem::VjoyHeld {
                device: v,
                holder: holder(Some("joystick_gremlin.exe")),
                used: true,
            },
            Problem::VjoyHeld {
                device: v,
                holder: holder(None),
                used: true,
            },
            Problem::VjoyHeld {
                device: v,
                holder: holder(None),
                used: false,
            },
            Problem::VjoyDeviceMissing { device: v },
            Problem::VjoyTooSmall {
                device: v,
                axes: vec![
                    sidestick_core::input::Axis::Rz,
                    sidestick_core::input::Axis::Ry,
                ],
                buttons: Some(40),
                hats: Some(1),
            },
            Problem::HidHideMissing,
            Problem::HidHideStopped,
            Problem::NotWhitelisted { blocking: true },
            Problem::NotWhitelisted { blocking: false },
            Problem::HidHideStillOpen,
            Problem::HiddenFromUs { device: d },
            Problem::NotHidden { device: d },
            Problem::HidHideOff { devices: 1 },
            Problem::HidHideOff { devices: 3 },
            Problem::DevicesOutOfSight { devices: 1 },
            Problem::DevicesOutOfSight { devices: 4 },
            Problem::HidHideUnreadable,
            Problem::HidHideBusy,
            Problem::DevicesArriving,
            Problem::DeviceOffline {
                device: d,
                required: true,
                doubt: false,
            },
            Problem::DeviceBusy {
                device: d,
                required: true,
                by: HeldBy::Logitech,
            },
            Problem::DeviceBusy {
                device: d,
                required: false,
                by: HeldBy::Other,
            },
            Problem::DeviceOffline {
                device: d,
                required: false,
                doubt: false,
            },
            Problem::IdenticalDevices {
                product: p(),
                count: 2,
                leds: true,
                twin: None,
            },
            Problem::IdenticalDevices {
                product: p(),
                count: 2,
                leds: false,
                twin: None,
            },
            Problem::AxesToCalibrate { devices: vec![d] },
            Problem::LedsToSetUp { devices: vec![d] },
            Problem::LedStandard { product: p() },
            Problem::LedUnknown {
                product: p(),
                usb: (0x044F, 0xB687),
                ask: true,
            },
            Problem::LedVendorTool {
                program: "VPC_LED_Control.exe".into(),
            },
            Problem::AppElevated,
            Problem::AddonFolder {
                folder: "x".into(),
                why: Refusal::Unreadable("line 1".into()),
            },
            Problem::AddonFolder {
                folder: "x".into(),
                why: Refusal::NotOurs("y".into()),
            },
            Problem::AddonFolder {
                folder: "x".into(),
                why: Refusal::Twice("y".into()),
            },
            Problem::AppElevated,
            Problem::GameElevated {
                game: "SC".into(),
                sure: true,
            },
            Problem::GameElevated {
                game: "SC".into(),
                sure: false,
            },
            last(LastEnd::Crashed {
                cause: None,
                more: 2,
            }),
            last(LastEnd::Crashed {
                cause: Some(StopCause::HelperTwice(Helper::DeviceListing)),
                more: 1,
            }),
            last(LastEnd::Stopped(Some(StopCause::VJoyWrite))),
            last(LastEnd::Stopped(None)),
            last(LastEnd::EndedBadly),
            Problem::CheckupNotRun,
            Problem::CheckupLater,
            Problem::SlowReports { device: d, hz: 125 },
            Problem::NotSignaling { device: d },
            Problem::Noisier {
                device: d,
                axis: sidestick_core::input::Axis::X,
                tenths: 25,
            },
            Problem::VjoyNoReadBack { device: v },
            Problem::VjoyCalibrated { device: v },
            Problem::SlowDeviceList { ms: 1800 },
        ]
        .into_iter()
        .chain(
            [
                AddonProblem::Waits,
                AddonProblem::Restarting,
                AddonProblem::Stopped,
                AddonProblem::NotWhileAdmin,
                AddonProblem::CantStart,
                AddonProblem::OtherVersion { theirs: 0 },
                AddonProblem::OtherVersion { theirs: 99 },
                AddonProblem::NoData,
                AddonProblem::Missing(vec!["a".into(), "b".into()]),
                AddonProblem::NeedsFile {
                    file: "SimConnect".into(),
                    trouble: sidestick_core::game::addon::FileTrouble::NotFound,
                },
                AddonProblem::NeedsFile {
                    file: "SimConnect".into(),
                    trouble: sidestick_core::game::addon::FileTrouble::WontLoad,
                },
                AddonProblem::FileWarning {
                    file: "SimConnect".into(),
                    warning: sidestick_core::game::addon::FileWarning::PickGone,
                },
                AddonProblem::FileWarning {
                    file: "SimConnect".into(),
                    warning: sidestick_core::game::addon::FileWarning::Last(
                        sidestick_core::game::addon::FileTrouble::NotFound,
                    ),
                },
                AddonProblem::FileWarning {
                    file: "SimConnect".into(),
                    warning: sidestick_core::game::addon::FileWarning::Last(
                        sidestick_core::game::addon::FileTrouble::WontLoad,
                    ),
                },
            ]
            .map(|what| Problem::Addon {
                device: d,
                game: "SC".into(),
                what,
            }),
        )
        .collect()
    }

    /// "vJoy: fixed", the old title below (struck through when drawn), not "Fixed: vJoy is disabled".
    #[test]
    fn a_fixed_finding_says_its_line_and_keeps_its_old_title() {
        let w = Words::english();
        let fixed = Notice::Setup {
            check: sidestick_core::check::Check::VjoyInstalled,
            problem: Problem::VjoyDisabled,
            level: sidestick_core::level::Level::Red,
            change: sidestick_core::setup::Change::Fixed,
        };
        let (title, detail) = word(&w, &fixed, &|_| String::new());
        assert_eq!(title, "vJoy: fixed");
        assert_eq!(detail, "vJoy is disabled");
    }

    /// Core's waits and their end words are one list: each finding that waits ends in its own words, in English and
    /// French, the rest says "…: fixed".
    #[test]
    fn every_wait_ends_in_its_own_words() {
        use sidestick_core::setup::Change;
        for problem in every_problem() {
            let notice = |change| Notice::Setup {
                check: sidestick_core::check::Check::VjoyInstalled,
                problem: problem.clone(),
                level: sidestick_core::level::Level::Orange,
                change,
            };
            let waits = notice(Change::Found).waits();
            assert_eq!(wait_done(&problem).is_some(), waits, "{problem:?}");
            for w in [Words::english(), Words::french()] {
                let (title, _) = word(&w, &notice(Change::Fixed), &|_| String::new());
                assert_ne!(
                    Some(title.as_str()),
                    wait_done(&problem),
                    "{problem:?}: no words"
                );
                let fixed = title.ends_with("fixed") || title.ends_with("corrigé");
                assert_eq!(fixed, !waits, "{problem:?}: {title}");
            }
        }
    }

    #[test]
    fn every_notice_has_its_words_in_english() {
        let w = Words::english();
        let label = |_| "Rudder".to_string();
        for notice in every_notice() {
            let (title, detail) = word(&w, &notice, &label);
            for text in [&title, &detail] {
                assert!(
                    !text.contains("notice.") && !text.starts_with("setup.") && !text.contains('{'),
                    "{notice:?}: {text:?}"
                );
            }
            assert!(!title.is_empty(), "{notice:?}");
        }
    }

    #[test]
    fn every_level_has_a_word_of_its_own() {
        let w = Words::english();
        let mut words: Vec<String> = Level::ALL.iter().map(|&l| level_word(&w, l)).collect();
        for word in &words {
            assert!(!word.starts_with("level."), "not in en.toml: {word}");
        }
        words.sort();
        words.dedup();
        assert_eq!(words.len(), 6);
    }

    #[test]
    fn the_numbers_fit_a_tray_tooltip() {
        let w = Words::english();
        assert_eq!(
            numbers(&w, 331.4, None),
            "331 updates/s",
            "before the first second"
        );
        let n = crate::model::Numbers {
            thinking_ms: Some(0.034),
            cpu: 2.66,
            memory_mb: 211.6,
        };
        assert_eq!(
            numbers(&w, 331.4, Some(n)),
            "331 updates/s · think 0.03 ms · CPU 2.7 % · 212 MB"
        );
        let idle = crate::model::Numbers {
            thinking_ms: None,
            ..n
        };
        assert!(numbers(&w, 0.0, Some(idle)).contains("think - ms"));
        // The tray's hover, with big values: under Windows' 127 characters.
        let big = crate::model::Numbers {
            thinking_ms: Some(123.45),
            cpu: 1234.5,
            memory_mb: 99_999.0,
        };
        let tip = w.get(
            "tray.tooltip_on",
            &[
                ("state", &w.get("engine.on", &[])),
                ("numbers", &numbers(&w, 99_999.0, Some(big))),
            ],
        );
        assert!(tip.chars().count() < 127, "{tip}");
    }
}
