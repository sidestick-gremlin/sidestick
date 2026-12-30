//! The doctor on fake setups: the severity rules, the waits, the lines, the summary, Switch on.

use std::collections::{BTreeMap, BTreeSet};

use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::output::{Output, VJoyAxis, VJoyButton, VJoyHat, VJoyId};
use sidestick_core::setup::HeldBy;
use sidestick_doctor::facts::*;
use sidestick_doctor::report::{Button, Line, Outcome, Status};
use sidestick_doctor::{
    Check, Group, Helper, Level, Probes, Problem, Report, SwitchOn, Told, light_check,
};
use sidestick_doctor::{LastEnd, LastSession};
use uuid::Uuid;

fn dev(n: u128) -> DeviceId {
    DeviceId(Uuid::from_u128(n))
}

fn used(n: u128) -> UsedDevice {
    UsedDevice {
        panel: false,
        busy: None,
        doubt: false,
        id: dev(n),
        required: true,
        online: true,
        plugged_in: true,
        hidden: Some(true),
        recent: false,
    }
}

fn vjoy_device(buttons: u16) -> VjoyDevice {
    VjoyDevice {
        axes: Axis::ALL.into_iter().collect(),
        buttons,
        hats: 4,
        held_by: None,
    }
}

/// A setup, all good: vJoy 1 and 2, HidHide hiding both devices, the checkup done.
fn healthy() -> Facts {
    Facts {
        bindings: None,
        waits_kept: Vec::new(),
        addons: Default::default(),
        vjoy: VjoyFacts::Ready {
            driver: 0x222,
            devices: BTreeMap::from([(VJoyId(1), vjoy_device(32)), (VJoyId(2), vjoy_device(32))]),
        },
        hidhide: HidHideFacts::Read {
            active: true,
            whitelisted: true,
        },
        hidhide_busy: false,
        devices: DeviceFacts {
            used: vec![used(1), used(2)],
            ..Default::default()
        },
        leds: LedFacts::default(),
        admin: AdminFacts::default(),
        vjoy_changing: false,
        last_session: None,
        checkup: CheckupState::Done,
        checkup_found: vec![],
    }
}

fn needs() -> VjoyNeeds {
    VjoyNeeds::from_outputs([
        Output::VJoyAxis(VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        }),
        Output::VJoyButton(VJoyButton {
            device: VJoyId(1),
            button: 12,
        }),
        Output::VJoyButton(VJoyButton {
            device: VJoyId(2),
            button: 3,
        }),
    ])
}

fn told() -> Told {
    Told {
        bindings: None,
        waits_kept: Vec::new(),
        addons: Default::default(),
        needs: needs(),
        checkup: CheckupState::Done,
        checkup_found: vec![],
        vjoy_changing: false,
    }
}

fn problems(report: &Report, check: Check) -> Vec<(Level, Problem)> {
    match report.outcome(check) {
        Outcome::Checked(f) => f.iter().map(|f| (f.level, f.problem.clone())).collect(),
        Outcome::Waits(dep) => panic!("{check:?} waits for {dep:?}"),
    }
}

fn line(report: &Report, group: Group) -> Line {
    report.line(group)
}

#[test]
fn a_healthy_setup_is_all_green() {
    let r = Report::evaluate(&healthy(), &needs());
    let s = r.summary();
    assert_eq!((s.level, s.to_fix, s.notes), (Level::Green, 0, 0));
    assert!(r.lines().iter().all(|l| l.status == Status::Ok));
    assert_eq!(r.switch_on(), SwitchOn::Go);
    // The checkup's line always offers "Run"; no other line has a button.
    let buttons: Vec<_> = r.lines().into_iter().map(|l| l.button).collect();
    assert_eq!(
        buttons,
        [None, None, None, None, None, None, Some(Button::Run)]
    );
}

#[test]
fn needs_keep_the_axes_and_the_highest_button_and_hat() {
    let n = VjoyNeeds::from_outputs([
        Output::VJoyButton(VJoyButton {
            device: VJoyId(3),
            button: 40,
        }),
        Output::VJoyButton(VJoyButton {
            device: VJoyId(3),
            button: 7,
        }),
        Output::VJoyHat(VJoyHat {
            device: VJoyId(3),
            hat: 2,
        }),
        Output::VJoyAxis(VJoyAxis {
            device: VJoyId(3),
            axis: Axis::Rz,
        }),
    ]);
    let u = &n.0[&VJoyId(3)];
    assert_eq!((u.buttons, u.hats), (40, 2));
    assert_eq!(u.axes, BTreeSet::from([Axis::Rz]));
}

#[test]
fn without_vjoy_its_other_checks_and_the_checkup_wait() {
    let mut f = healthy();
    f.vjoy = VjoyFacts::NotInstalled;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyInstalled),
        [(Level::Red, Problem::VjoyMissing)]
    );
    for c in [
        Check::VjoyFork,
        Check::VjoyFree,
        Check::VjoyFits,
        Check::Checkup,
    ] {
        assert_eq!(r.outcome(c), &Outcome::Waits(Check::VjoyInstalled), "{c:?}");
    }
    // The rest checks on its own.
    assert_eq!(problems(&r, Check::DevicesOnline), []);
    // The vJoy line shows its worst; the checkup's line waits, no button.
    assert_eq!(line(&r, Group::Vjoy).status, Status::Red);
    assert_eq!(line(&r, Group::Vjoy).button, Some(Button::Fix));
    let full = line(&r, Group::Checkup);
    assert_eq!(
        (full.status, full.button),
        (Status::Waits(Check::VjoyInstalled), None)
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn a_disabled_driver_is_red_with_turn_vjoy_on_first() {
    let mut f = healthy();
    f.vjoy = VjoyFacts::Disabled;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyInstalled),
        [(Level::Red, Problem::VjoyDisabled)]
    );
    let cards = r.cards(Group::Vjoy);
    // "Turn vJoy on" first, the guide after it.
    assert_eq!(
        cards[0].helpers,
        [Helper::TurnVjoyOn, Helper::OpenGuide(Check::VjoyInstalled)]
    );
}

#[test]
fn the_old_vjoy_only_warns() {
    let mut f = healthy();
    if let VjoyFacts::Ready { driver, .. } = &mut f.vjoy {
        *driver = 0x219;
    }
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyFork),
        [(Level::Orange, Problem::VjoyLegacy { driver: 0x219 })]
    );
    assert_eq!(line(&r, Group::Vjoy).button, Some(Button::Review));
    assert_eq!(r.summary().level, Level::Orange);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

#[test]
fn joystick_gremlin_holding_a_used_vjoy_device_is_red_an_unused_one_yellow() {
    let mut f = healthy();
    let VjoyFacts::Ready { devices, .. } = &mut f.vjoy else {
        unreachable!()
    };
    let jg = Holder {
        pid: Some(4242),
        program: Some("joystick_gremlin.exe".into()),
    };
    devices.get_mut(&VJoyId(2)).unwrap().held_by = Some(jg.clone());
    devices.insert(
        VJoyId(3),
        VjoyDevice {
            held_by: Some(jg.clone()),
            ..vjoy_device(8)
        },
    );
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyFree),
        [
            (
                Level::Red,
                Problem::VjoyHeld {
                    device: VJoyId(2),
                    holder: jg.clone(),
                    used: true
                }
            ),
            (
                Level::Yellow,
                Problem::VjoyHeld {
                    device: VJoyId(3),
                    holder: jg,
                    used: false
                }
            ),
        ]
    );
    assert!(
        r.cards(Group::Vjoy)[0].helpers.is_empty(),
        "its title names who"
    );
}

#[test]
fn an_unused_vjoy_device_held_doesnt_block() {
    let mut f = healthy();
    let VjoyFacts::Ready { devices, .. } = &mut f.vjoy else {
        unreachable!()
    };
    devices.insert(
        VJoyId(3),
        VjoyDevice {
            held_by: Some(Holder {
                pid: None,
                program: None,
            }),
            ..vjoy_device(8)
        },
    );
    let r = Report::evaluate(&f, &needs());
    assert_eq!(line(&r, Group::Vjoy).status, Status::Yellow);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

#[test]
fn a_vjoy_device_too_small_or_missing_is_red() {
    let mut f = healthy();
    let VjoyFacts::Ready { devices, .. } = &mut f.vjoy else {
        unreachable!()
    };
    devices.insert(
        VJoyId(1),
        VjoyDevice {
            axes: BTreeSet::from([Axis::Y]),
            ..vjoy_device(8)
        },
    );
    devices.remove(&VJoyId(2));
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyFits),
        [
            (
                Level::Red,
                Problem::VjoyTooSmall {
                    device: VJoyId(1),
                    axes: vec![Axis::X],
                    buttons: Some(12),
                    hats: None
                }
            ),
            (Level::Red, Problem::VjoyDeviceMissing { device: VJoyId(2) }),
        ]
    );
    assert_eq!(line(&r, Group::Vjoy).problems, 2);
}

#[test]
fn without_hidhide_its_checks_wait_and_switch_on_is_refused() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::NotInstalled;
    f.devices.used.iter_mut().for_each(|d| d.hidden = None);
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::HidHideInstalled),
        [(Level::Red, Problem::HidHideMissing)]
    );
    assert_eq!(
        r.outcome(Check::Whitelisted),
        &Outcome::Waits(Check::HidHideInstalled)
    );
    assert_eq!(
        r.outcome(Check::DevicesHidden),
        &Outcome::Waits(Check::HidHideInstalled)
    );
    assert_eq!(line(&r, Group::HidHide).status, Status::Red);
    // Red: no way round it.
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn not_whitelisted_is_red_when_hidhide_hides_a_used_device_and_not_reported_offline() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    // Hidden from us too: DirectInput can't see them.
    f.devices.used.iter_mut().for_each(|d| d.online = false);
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Red, Problem::NotWhitelisted { blocking: true })]
    );
    // Not "offline": one orange line pointing at HidHide.
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Orange, Problem::DevicesOutOfSight { devices: 2 })]
    );
    assert_eq!(
        r.cards(Group::HidHide)[0].helpers,
        [
            Helper::CopyPathAndOpenHidHide,
            Helper::OpenGuide(Check::Whitelisted)
        ]
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn not_whitelisted_is_red_on_a_new_users_start_with_controllers_hidden_from_us() {
    // No profile, no device used: the sticks hidden from us are what matters.
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    f.devices.used.clear();
    f.devices.hidden_from_us = 4;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Red, Problem::NotWhitelisted { blocking: true })]
    );
    // None hidden from us: still only a warning.
    f.devices.hidden_from_us = 0;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Orange, Problem::NotWhitelisted { blocking: false })]
    );
    // HidHide's switch off hides nothing: orange, not red.
    f.devices.hidden_from_us = 4;
    f.hidhide = HidHideFacts::Read {
        active: false,
        whitelisted: false,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Orange, Problem::NotWhitelisted { blocking: false })]
    );
}

#[test]
fn devices_on_their_way_hold_the_setup_cards_with_a_quiet_line() {
    // Just whitelisted: the devices come in a few seconds.
    let mut f = healthy();
    f.devices.need_axes = vec![dev(1)];
    f.devices.need_leds = vec![dev(1)];
    f.devices.arriving = 3;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesSetUp),
        [(Level::Gray, Problem::DevicesArriving)]
    );
    // The LEDs' card waits quietly with them.
    assert!(problems(&r, Check::LedsSetUp).is_empty());
    assert_eq!(r.switch_on(), SwitchOn::Go);
    f.devices.arriving = 0;
    let r = Report::evaluate(&f, &needs());
    assert!(matches!(
        problems(&r, Check::DevicesSetUp).as_slice(),
        [(Level::Yellow, Problem::AxesToCalibrate { .. })]
    ));
}

#[test]
fn not_whitelisted_only_warns_while_nothing_used_is_hidden() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    f.devices
        .used
        .iter_mut()
        .for_each(|d| d.hidden = Some(false));
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Orange, Problem::NotWhitelisted { blocking: false })]
    );
    // And both devices are seen by the game.
    assert_eq!(problems(&r, Check::DevicesHidden).len(), 2);
}

#[test]
fn not_whitelisted_but_the_hidden_devices_seen_anyway_only_warns() {
    // HidHide hides them, we read ourselves as not whitelisted, yet DirectInput sees them: our reading of the
    // whitelist is what's wrong (a path form we didn't expect), so no red.
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Orange, Problem::NotWhitelisted { blocking: false })]
    );
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

#[test]
fn not_hidden_is_orange_when_hidhides_list_has_an_entry_we_cant_read() {
    // Red only on a sure reading (D27): a red "not hidden" refuses Switch on with no way round.
    let mut f = healthy();
    f.devices.used[1].hidden = Some(false);
    f.devices.hiding_unsure = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Orange, Problem::NotHidden { device: dev(2) })]
    );
    f.devices.hiding_unsure = false;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Red, Problem::NotHidden { device: dev(2) })]
    );
}

#[test]
fn hidhide_switched_off_is_red_before_any_profile_with_controllers_plugged_in() {
    // First run, no profile yet (D26's first half): the game controllers we see count.
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: false,
        whitelisted: true,
    };
    f.devices.used.clear();
    f.devices.controllers = 3;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Red, Problem::HidHideOff { devices: 3 })]
    );
    // Nothing plugged in: nothing to hide yet.
    f.devices.controllers = 0;
    let r = Report::evaluate(&f, &needs());
    assert!(problems(&r, Check::DevicesHidden).is_empty());
}

#[test]
fn hidhide_switched_off_is_one_card_for_every_online_device() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: false,
        whitelisted: true,
    };
    f.devices.used.push(UsedDevice {
        online: false,
        plugged_in: false,
        ..used(3)
    });
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Red, Problem::HidHideOff { devices: 2 })]
    );
    assert_eq!(
        r.cards(Group::HidHide)[0].helpers,
        [Helper::OpenHidHide, Helper::OpenGuide(Check::DevicesHidden)]
    );
}

#[test]
fn unreadable_hidhide_is_a_note_and_a_hidden_device_is_still_caught() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::Unreadable;
    f.devices.used.iter_mut().for_each(|d| d.hidden = None);
    // Windows lists device 2, DirectInput doesn't see it: hidden from us.
    f.devices.used[1].online = false;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Gray, Problem::HidHideUnreadable)]
    );
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(Level::Red, Problem::HiddenFromUs { device: dev(2) })]
    );
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Orange, Problem::DevicesOutOfSight { devices: 1 })]
    );
}

#[test]
fn a_required_device_offline_is_red_with_switch_on_anyway_an_optional_one_a_gray_note() {
    let mut f = healthy();
    f.devices.used[0].online = false;
    f.devices.used[0].plugged_in = false;
    f.devices.used.push(UsedDevice {
        required: false,
        online: false,
        plugged_in: false,
        ..used(3)
    });
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [
            (
                Level::Red,
                Problem::DeviceOffline {
                    device: dev(1),
                    required: true,
                    doubt: false,
                }
            ),
            (
                Level::Gray,
                Problem::DeviceOffline {
                    device: dev(3),
                    required: false,
                    doubt: false,
                }
            ),
        ]
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: true });
    // The required one's card asks whether it's needed at all; the optional one's doesn't.
    let cards = r.cards(Group::Devices);
    assert_eq!(
        cards[0].helpers,
        [
            Helper::NotNeeded(dev(1)),
            Helper::OpenGuide(Check::DevicesOnline)
        ]
    );
    assert_eq!(cards[1].helpers, [Helper::OpenGuide(Check::DevicesOnline)]);
}

#[test]
fn no_device_reachable_cant_be_overridden() {
    let mut f = healthy();
    f.devices.used.iter_mut().for_each(|d| {
        d.online = false;
        d.plugged_in = false;
    });
    let r = Report::evaluate(&f, &needs());
    assert!(r.no_device_reachable);
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn notes_have_no_color_and_sit_on_their_line() {
    let mut f = healthy();
    f.leds.interfaces = vec![LedInterface {
        product: "A LampArray pad".into(),
        usb: (0x044F, 0xB687),
        // Asked already: its card calms to a note (a standard LED device shows nothing until we drive them).
        kind: LedKind::Unknown,
        asked: true,
    }];
    let r = Report::evaluate(&f, &needs());
    let s = r.summary();
    assert_eq!((s.level, s.to_fix, s.notes), (Level::Green, 0, 1));
    let d = line(&r, Group::Leds);
    assert_eq!(
        (d.status, d.notes, d.button),
        (Status::Note, 1, Some(Button::See))
    );
}

#[test]
fn an_unknown_led_interface_asks_once() {
    let mut f = healthy();
    let unknown = |asked| LedInterface {
        product: "Mystery panel".into(),
        usb: (0x044F, 0xB687),
        kind: LedKind::Unknown,
        asked,
    };
    f.leds.interfaces = vec![unknown(false)];
    let r = Report::evaluate(&f, &needs());
    assert_eq!(r.cards(Group::Leds)[0].finding.level, Level::Orange);
    assert_eq!(
        r.cards(Group::Leds)[0].helpers,
        [
            Helper::NoThanksLed(0x044F, 0xB687),
            Helper::ShareLed(0x044F, 0xB687)
        ]
    );
    f.leds.interfaces = vec![unknown(true)];
    let r = Report::evaluate(&f, &needs());
    assert_eq!(r.cards(Group::Leds)[0].finding.level, Level::Gray);
    // Once asked: a note, "Help us add it…" still there (you can still change your mind).
    assert_eq!(
        r.cards(Group::Leds)[0].helpers,
        [Helper::ShareLed(0x044F, 0xB687)]
    );
}

#[test]
fn cards_come_worst_first() {
    let mut f = healthy();
    f.devices.need_axes = vec![dev(1)];
    f.devices.identical = vec![IdenticalSet {
        product: "Twin".into(),
        count: 2,
        leds: false,
        drives_required: false,
        twin: None,
    }];
    f.devices.used[1].online = false;
    f.devices.used[1].plugged_in = false;
    let r = Report::evaluate(&f, &needs());
    let order: Vec<_> = r
        .cards(Group::Devices)
        .iter()
        .map(|c| c.finding.level)
        .collect();
    assert_eq!(order, [Level::Red, Level::Orange, Level::Yellow]);
    assert_eq!(line(&r, Group::Devices).problems, 3);
}

#[test]
fn a_crash_and_a_vendor_tool_warn() {
    let mut f = healthy();
    f.last_session = crash(false);
    f.leds.vendor_tools = vec!["VPC_LED_Control.exe".into()];
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        r.cards(Group::LastSession)[0].helpers,
        [
            Helper::ShowCrashFile,
            Helper::SendReport,
            Helper::LastSessionSeen
        ]
    );
    assert_eq!(r.summary().to_fix, 2);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

pub fn crash(seen: bool) -> Option<LastSession> {
    Some(LastSession {
        end: LastEnd::Crashed {
            cause: None,
            more: 0,
        },
        seen,
    })
}

/// The "What happened" block's three cases (DESIGN.md "The doctor" point 9, step 5): orange while its block shows, a
/// gray note once seen or for a session that just ended badly; "Got it" only on the block, the crash file only for a
/// crash, no report for a power cut.
#[test]
fn the_last_session_s_three_cases() {
    use sidestick_core::notice::StopCause;
    let at = |last: Option<LastSession>| {
        let mut f = healthy();
        f.last_session = last;
        let r = Report::evaluate(&f, &needs());
        let cards = r.cards(Group::LastSession);
        assert!(cards.len() <= 1);
        (cards.first()).map(|c| (c.finding.level, c.helpers.clone()))
    };
    let stopped = |seen| {
        Some(LastSession {
            end: LastEnd::Stopped(Some(StopCause::VJoyWrite)),
            seen,
        })
    };
    let badly = LastSession {
        end: LastEnd::EndedBadly,
        seen: false,
    };
    assert_eq!(at(None), None);
    assert_eq!(
        at(crash(true)),
        Some((Level::Gray, vec![Helper::ShowCrashFile, Helper::SendReport]))
    );
    assert_eq!(
        at(stopped(false)),
        Some((
            Level::Orange,
            vec![Helper::SendReport, Helper::LastSessionSeen]
        ))
    );
    assert_eq!(
        at(stopped(true)),
        Some((Level::Gray, vec![Helper::SendReport]))
    );
    assert_eq!(at(Some(badly)), Some((Level::Gray, vec![])));
    // Only the block's two open the window by themselves.
    assert!(crash(false).unwrap().has_block() && stopped(false).unwrap().has_block());
    assert!(!badly.has_block() && !crash(true).unwrap().has_block());
}

#[test]
fn the_checkup_postponed_is_a_note() {
    let mut f = healthy();
    f.checkup = CheckupState::Later;
    let r = Report::evaluate(&f, &needs());
    let l = line(&r, Group::Checkup);
    assert_eq!((l.status, l.button), (Status::Note, Some(Button::Run)));
}

#[test]
fn changes_list_what_appeared_and_was_fixed() {
    let before = Report::evaluate(&healthy(), &needs());
    let mut f = healthy();
    f.devices.used[0].online = false;
    f.devices.used[0].plugged_in = false;
    let after = Report::evaluate(&f, &needs());
    let c = after.changes(&before);
    assert_eq!(c.appeared.len(), 1);
    assert_eq!(c.appeared[0].0, Check::DevicesOnline);
    assert!(c.worse.is_empty() && c.fixed.is_empty());
    assert_eq!(before.changes(&after).fixed.len(), 1);
    assert_eq!(after.changes(&after), Default::default());
}

/// Only an optional device missing: a note, nothing to fix, so go / no-go says go and
/// home's switch doesn't ask "Switch on anyway?" (`needs_confirming`: an orange or worse verdict); the tray keeps its
/// color (the worst thing to fix: none).
#[test]
fn an_optional_device_missing_switches_on_without_asking() {
    let mut f = healthy();
    f.devices.used.push(UsedDevice {
        required: false,
        online: false,
        plugged_in: false,
        ..used(3)
    });
    let r = Report::evaluate(&f, &needs());
    assert!(r.to_fix().is_empty());
    assert_eq!(
        sidestick_core::go::Verdict::from_setup(&r.setup()),
        sidestick_core::go::Verdict::Go
    );
}

#[test]
fn a_red_turning_into_a_note_says_nothing() {
    // A required device away, then ticked optional while away: the same finding, now a gray
    // note: a note is said nowhere, the user sees it turn gray where they ticked it.
    let away = |required| {
        let mut f = healthy();
        f.devices.used[0].online = false;
        f.devices.used[0].plugged_in = false;
        f.devices.used[0].required = required;
        Report::evaluate(&f, &needs())
    };
    let c = away(false).changes(&away(true));
    assert_eq!(c, Default::default());
}

#[test]
fn a_finding_getting_worse_notifies_one_calming_down_doesnt() {
    let not_whitelisted = |hidden| {
        let mut f = healthy();
        f.hidhide = HidHideFacts::Read {
            active: true,
            whitelisted: false,
        };
        // Hidden from games and from us alike (we're not whitelisted): DirectInput can't see it.
        f.devices.used[0].hidden = Some(hidden);
        f.devices.used[0].online = !hidden;
        f.devices.used[1].hidden = Some(false);
        Report::evaluate(&f, &needs())
    };
    // Orange (nothing used is hidden), then red (one is): the same finding, worse. Device 1, visible to games
    // before, is now hidden: that card is fixed.
    let orange = not_whitelisted(false);
    let red = not_whitelisted(true);
    let c = red.changes(&orange);
    // Device 1 out of our sight now: its orange line under Devices appears (no notification of its own: the app's).
    assert_eq!(c.appeared.len(), 1);
    assert_eq!(
        c.appeared[0].1.problem,
        Problem::DevicesOutOfSight { devices: 1 }
    );
    assert_eq!(c.fixed.len(), 1);
    assert_eq!(c.fixed[0].1.problem, Problem::NotHidden { device: dev(1) });
    assert_eq!(c.worse.len(), 1);
    assert_eq!(c.worse[0].1.level, Level::Red);
    // An unknown LED interface once asked: orange to a note, its card updates, no notification.
    let led = |asked| {
        let mut f = healthy();
        f.leds.interfaces = vec![LedInterface {
            product: "Mystery panel".into(),
            usb: (0x044F, 0xB687),
            kind: LedKind::Unknown,
            asked,
        }];
        Report::evaluate(&f, &needs())
    };
    assert_eq!(led(true).changes(&led(false)), Default::default());
}

#[test]
fn every_check_has_a_place_and_the_order_is_fixed() {
    let groups: Vec<_> = sidestick_doctor::check::Check::ALL
        .iter()
        .map(|c| c.group())
        .collect();
    let mut sorted = groups.clone();
    sorted.sort();
    assert_eq!(groups, sorted, "checks are listed group by group");
    let r = Report::evaluate(&healthy(), &needs());
    let lines: Vec<_> = r.lines().iter().map(|l| l.group).collect();
    let without_addons: Vec<_> = (Group::ALL.into_iter())
        .filter(|g| !matches!(g, Group::Addons | Group::Bindings))
        .collect();
    assert_eq!(
        lines, without_addons,
        "the add-ons' line only when there's one"
    );
    // A dependency always comes before the check that waits for it.
    for c in Check::ALL {
        for dep in c.depends_on() {
            assert!(*dep < c, "{c:?}");
        }
    }
}

struct Fake(Facts);

impl Probes for Fake {
    fn vjoy(&mut self) -> VjoyFacts {
        self.0.vjoy.clone()
    }
    fn hidhide(&mut self) -> HidHideFacts {
        self.0.hidhide.clone()
    }
    fn devices(&mut self) -> DeviceFacts {
        self.0.devices.clone()
    }
    fn leds(&mut self) -> LedFacts {
        self.0.leds.clone()
    }
    fn admin(&mut self) -> AdminFacts {
        self.0.admin.clone()
    }
    fn last_session(&mut self) -> Option<LastSession> {
        self.0.last_session
    }
}

#[test]
fn the_light_check_runs_on_the_probes() {
    let mut f = healthy();
    f.last_session = crash(false);
    let r = light_check(&mut Fake(f.clone()), &told(), None);
    assert_eq!(r, Report::evaluate(&f, &needs()));
}

#[test]
fn a_check_that_starts_waiting_keeps_its_findings() {
    // vJoy 2 held, then vJoy disabled, then enabled again.
    let mut held = healthy();
    let VjoyFacts::Ready { devices, .. } = &mut held.vjoy else {
        unreachable!()
    };
    devices.get_mut(&VJoyId(2)).unwrap().held_by = Some(Holder {
        pid: Some(42),
        program: Some("joystick_gremlin.exe".into()),
    });
    let mut disabled = held.clone();
    disabled.vjoy = VjoyFacts::Disabled;
    let run =
        |f: &Facts, before: Option<&Report>| light_check(&mut Fake(f.clone()), &told(), before);
    let first = run(&held, None);
    assert_eq!(first.outcome(Check::VjoyFree).worst(), Some(Level::Red));
    // Disabled: checks 2-4 wait. Only "vJoy disabled" is new; "vJoy 2 held" isn't fixed, it waits.
    let second = run(&disabled, Some(&first));
    assert_eq!(
        second.outcome(Check::VjoyFree),
        &Outcome::Waits(Check::VjoyInstalled)
    );
    let c = second.changes(&first);
    assert_eq!(c.appeared.len(), 1, "{c:?}");
    assert_eq!(c.appeared[0].1.problem, Problem::VjoyDisabled);
    assert!(c.fixed.is_empty() && c.worse.is_empty(), "{c:?}");
    // Still disabled on the next run: still carried, nothing changes.
    let third = run(&disabled, Some(&second));
    assert_eq!(third.changes(&second), Default::default());
    // Enabled again, still held: only "vJoy disabled" is fixed; "vJoy 2 held" doesn't come back as new.
    let fourth = run(&held, Some(&third));
    let c = fourth.changes(&third);
    assert!(c.appeared.is_empty() && c.worse.is_empty(), "{c:?}");
    assert_eq!(c.fixed.len(), 1, "{c:?}");
    assert_eq!(c.fixed[0].1.problem, Problem::VjoyDisabled);
    // A carried finding isn't shown: the line waits, nothing counted.
    assert_eq!(second.line(Group::Vjoy).status, Status::Red);
    assert_eq!(second.summary().to_fix, 1);
}

#[test]
fn identical_devices_driving_a_required_one_are_a_no_go_else_they_wait() {
    let twins = |drives_required| {
        let mut f = healthy();
        f.devices.identical = vec![IdenticalSet {
            product: "VPC WarBRD".into(),
            count: 2,
            leds: true,
            drives_required,
            twin: None,
        }];
        Report::evaluate(&f, &needs())
    };
    // Which one drives the required part is unknown: On refused, no "anyway".
    let r = twins(true);
    assert_eq!(r.cards(Group::Devices)[0].finding.level, Level::Red);
    // No button: which twin is which can't be asked here (`twin: None`). Its detail says to try without a hub.
    assert!(r.cards(Group::Devices)[0].helpers.is_empty());
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
    // They drive nothing required: telling them apart can wait.
    let r = twins(false);
    assert_eq!(r.cards(Group::Devices)[0].finding.level, Level::Orange);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

#[test]
fn a_vjoy_change_running_is_red_and_vjoys_other_checks_wait() {
    // Its driver restarts meanwhile: what vJoy says then isn't to be believed.
    let mut f = healthy();
    f.vjoy_changing = true;
    f.vjoy = VjoyFacts::Disabled;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyChanging),
        [(Level::Red, Problem::VjoyChanging)]
    );
    assert_eq!(
        r.outcome(Check::VjoyInstalled),
        &Outcome::Waits(Check::VjoyChanging)
    );
    assert_eq!(
        r.outcome(Check::VjoyFits),
        &Outcome::Waits(Check::VjoyInstalled)
    );
    assert_eq!(
        r.summary().to_fix,
        1,
        "only the change, not a disabled vJoy"
    );
    // No "anyway": it ends by itself.
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
    assert!(r.cards(Group::Vjoy)[0].helpers.is_empty());
}

#[test]
fn a_dll_and_driver_of_different_versions_are_red() {
    let mut f = healthy();
    f.vjoy = VjoyFacts::Mismatch {
        dll: 0x222,
        driver: 0x219,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyInstalled),
        [(
            Level::Red,
            Problem::VjoyMismatch {
                dll: 0x222,
                driver: 0x219
            }
        )]
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn the_fork_isnt_the_old_vjoy() {
    let r = Report::evaluate(&healthy(), &needs());
    assert!(
        problems(&r, Check::VjoyFork).is_empty(),
        "2.2.2 is the fork"
    );
}

#[test]
fn hidhide_stopped_is_red_and_its_checks_wait() {
    let mut f = healthy();
    f.hidhide = HidHideFacts::Stopped;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::HidHideInstalled),
        [(Level::Red, Problem::HidHideStopped)]
    );
    assert_eq!(
        r.outcome(Check::DevicesHidden),
        &Outcome::Waits(Check::HidHideInstalled)
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
}

#[test]
fn the_app_or_the_game_as_administrator_warn() {
    let game = |elevated| GameFacts {
        name: "StarCitizen.exe".into(),
        elevated,
    };
    let run = |app, g| {
        let mut f = healthy();
        f.admin = AdminFacts { app, game: g };
        Report::evaluate(&f, &needs())
    };
    let r = run(true, None);
    assert_eq!(
        problems(&r, Check::AppElevated),
        [(Level::Orange, Problem::AppElevated)]
    );
    assert_eq!(r.line(Group::Administrator).status, Status::Orange);
    assert_eq!(r.switch_on(), SwitchOn::Go);
    // The game as admin; Windows not saying: it may be.
    let r = run(false, Some(game(Some(true))));
    let found = problems(&r, Check::GameElevated);
    assert_eq!(
        found,
        [(
            Level::Orange,
            Problem::GameElevated {
                game: "StarCitizen.exe".into(),
                sure: true
            }
        )]
    );
    let r = run(false, Some(game(None)));
    assert!(matches!(
        problems(&r, Check::GameElevated)[0].1,
        Problem::GameElevated { sure: false, .. }
    ));
    assert!(problems(&run(false, Some(game(Some(false)))), Check::GameElevated).is_empty());
    // We run as admin too: our keys reach it, only the app's own warning.
    let r = run(true, Some(game(Some(true))));
    assert!(problems(&r, Check::GameElevated).is_empty());
}

/// `bindings.toml` that never loaded: one red, no device called missing (their line waits for it), Switch on refused. Broken after a
/// good read: said too, but the devices are checked as usual and nothing is blocked.
#[test]
fn a_broken_bindings_file_is_the_one_thing_said() {
    let run = |kept| {
        let mut facts = healthy();
        facts.devices.used[0].online = false;
        facts.devices.used[0].required = true;
        facts.bindings = Some(Problem::BindingsUnreadable {
            file: "bindings.toml".into(),
            kept,
            error: "e".into(),
        });
        Report::evaluate(&facts, &needs())
    };
    let r = run(false);
    assert_eq!(r.summary().to_fix, 1, "{:?}", r.to_fix());
    assert_eq!(
        line(&r, Group::Devices).status,
        Status::Waits(Check::BindingsRead)
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: false });
    assert_eq!(r.lines()[0].group, Group::Bindings);
    let r = run(true);
    assert_eq!(line(&r, Group::Bindings).status, Status::Red);
    assert_eq!(line(&r, Group::Devices).status, Status::Red, "really away");
    let mut facts = r.facts.clone();
    facts.devices.used[0].online = true;
    let r = Report::evaluate(&facts, &needs());
    assert_eq!(r.switch_on(), SwitchOn::Go);
    assert!(r.setup().found.is_empty() && !r.setup().hard);
}

#[test]
fn the_administrator_line_sits_after_the_leds() {
    let order: Vec<_> = Group::ALL.into_iter().collect();
    let at = |g| order.iter().position(|&x| x == g).unwrap();
    // The add-ons' line between them, shown only when the profile uses one (3b).
    assert_eq!(at(Group::Addons), at(Group::Leds) + 1);
    assert_eq!(at(Group::Administrator), at(Group::Addons) + 1);
    assert_eq!(at(Group::LastSession), at(Group::Administrator) + 1);
}

#[test]
fn a_device_dropping_out_3_times_is_orange_until_got_it() {
    // The stethoscope's footer orange, a card with "Got it"; Switch on still allowed.
    let mut f = healthy();
    f.devices.dropouts = vec![(dev(1), 4)];
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesSteady),
        [(
            Level::Orange,
            Problem::Dropouts {
                device: dev(1),
                times: 4
            }
        )]
    );
    assert_eq!(line(&r, Group::Devices).status, Status::Orange);
    assert_eq!(r.cards(Group::Devices)[0].helpers, [Helper::GotIt(dev(1))]);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

#[test]
fn a_device_away_less_than_the_grace_is_orange_then_red() {
    // Off as On, a blink is orange ("offline"), red once it's away past the grace.
    let mut f = healthy();
    f.devices.used[0].online = false;
    f.devices.used[0].plugged_in = false;
    f.devices.used[0].recent = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(line(&r, Group::Devices).status, Status::Orange);
    assert_eq!(r.switch_on(), SwitchOn::Go);
    f.devices.used[0].recent = false;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(line(&r, Group::Devices).status, Status::Red);
}

/// The pretend switch's safety: each fault shows on its own card and only adds
/// problems; laid over a really broken setup, the real problem still shows and Switch on is still refused.
#[test]
fn each_pretend_fault_shows_and_never_hides_a_real_problem() {
    use sidestick_doctor::pretend::{Fault, Pretend};
    let fake = |facts: &Facts, fault: Fault| {
        let mut f = facts.clone();
        Pretend {
            faults: [fault].into(),
            ..Pretend::default()
        }
        .apply(&mut f, &needs());
        Report::evaluate(&f, &needs())
    };
    let healthy_report = Report::evaluate(&healthy(), &needs());
    // Really broken: vJoy's DLL missing.
    let mut broken = healthy();
    broken.vjoy = VjoyFacts::NotInstalled;
    for fault in Fault::ALL {
        let r = fake(&healthy(), fault);
        let shown = r.cards(fault.check().group()).len() + problems(&r, fault.check()).len();
        assert!(shown > 0, "{} shows nothing", fault.name());
        assert!(
            r.findings().count() >= healthy_report.findings().count(),
            "{} hid a finding",
            fault.name()
        );
        let r = fake(&broken, fault);
        assert!(
            r.to_fix().iter().any(|(c, _)| *c == Check::VjoyInstalled),
            "{} hid the real vJoy problem",
            fault.name()
        );
        assert!(
            matches!(r.switch_on(), SwitchOn::Refused { .. }),
            "{} let a broken setup switch on",
            fault.name()
        );
    }
}

/// What go / no-go reads: what's to fix, worst first, and `hard` exactly when "Switch on anyway" isn't offered.
#[test]
fn the_setups_verdict_is_hard_only_past_a_required_device_offline() {
    let setup = |f: &Facts| Report::evaluate(f, &needs()).setup();
    let s = setup(&healthy());
    assert!(s.found.is_empty() && !s.hard, "all good");
    // A required device offline, the other one online: refused, "anyway" allowed.
    let mut away = healthy();
    away.devices.used[1].online = false;
    away.devices.used[1].plugged_in = false;
    let s = setup(&away);
    assert!(!s.hard);
    assert_eq!(s.found[0].level, Level::Red);
    // Both offline: nothing reachable, refused for good.
    let mut none = away.clone();
    none.devices.used[0].online = false;
    none.devices.used[0].plugged_in = false;
    assert!(setup(&none).hard);
    // Another red beside it (vJoy missing): for good; an orange only (the app as admin): not refused.
    let mut vjoy = away.clone();
    vjoy.vjoy = VjoyFacts::NotInstalled;
    assert!(setup(&vjoy).hard);
    let mut admin = healthy();
    admin.admin.app = true;
    let s = setup(&admin);
    assert!(!s.hard);
    assert_eq!(s.found.len(), 1);
    assert_eq!(s.found[0].level, Level::Orange);
    // Worst first.
    let mut both = away;
    both.admin.app = true;
    let levels: Vec<Level> = setup(&both).found.iter().map(|f| f.level).collect();
    assert_eq!(levels, [Level::Red, Level::Orange]);
    for f in [healthy(), admin, both, none, vjoy] {
        let r = Report::evaluate(&f, &needs());
        assert_eq!(
            r.setup().hard,
            r.switch_on() == SwitchOn::Refused { anyway: false }
        );
    }
}

/// Some faults could hide a real problem by changing the facts it comes
/// from (`game_admin` cleared a real "runs as admin", `hidhide_off` turned a real "not whitelisted" orange,
/// `optional_away` made a required device optional, the HidHide ones erased the real hiding). By construction:
/// the real facts are checked too, each check keeps the worse. Over random runs and a few really broken setups,
/// no check is ever better than the real one, nor the verdict.
#[test]
fn a_pretend_run_never_shows_better_than_the_real_setup() {
    use sidestick_doctor::light_check_with;
    use sidestick_doctor::pretend::Pretend;
    let rank = |s: SwitchOn| match s {
        SwitchOn::Go => 0,
        SwitchOn::Refused { anyway: true } => 1,
        SwitchOn::Refused { anyway: false } => 2,
    };
    let mut broken = Vec::new();
    let mut f = healthy();
    f.admin.app = true;
    broken.push(("runs as admin", f));
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    f.devices.used[0].online = false;
    broken.push(("not whitelisted, a used device hidden from us", f));
    let mut f = healthy();
    f.devices.used[1].online = false;
    f.devices.used[1].plugged_in = false;
    broken.push(("a required device away", f));
    let mut f = healthy();
    f.devices.used[0].hidden = Some(false);
    broken.push(("a used device not hidden", f));
    let mut f = healthy();
    f.vjoy = VjoyFacts::NotInstalled;
    broken.push(("no vJoy", f));
    for (what, real) in &broken {
        let truth = Report::evaluate(real, &needs());
        for seed in 1..300 {
            let pretend = Pretend::random(seed);
            let r = light_check_with(&mut Fake(real.clone()), &told(), None, |f| {
                pretend.apply(f, &needs())
            });
            for check in Check::ALL {
                let Some(real_worst) = truth.outcome(check).worst().filter(|l| l.to_fix()) else {
                    continue;
                };
                assert!(
                    r.outcome(check).worst() >= Some(real_worst),
                    "{what}, seed {seed} {:?}: {check:?} hid {real_worst:?}",
                    pretend.names()
                );
            }
            assert!(
                rank(r.switch_on()) >= rank(truth.switch_on()),
                "{what}, seed {seed} {:?}: switches on",
                pretend.names()
            );
            assert!(r.summary().level >= truth.summary().level);
        }
    }
}

/// On a brand-new start (no profile) a random run could pick faults with
/// nothing to act on (`required_away`, `vjoy_held`, `not_hidden`…) and first run would pass at once. Picked among those
/// that show on this setup, every one shows and the run still has its red.
#[test]
fn a_random_run_on_a_brand_new_start_picks_only_faults_that_show() {
    use sidestick_doctor::pretend::{Fault, Pretend};
    let mut fresh = healthy();
    fresh.devices.used.clear();
    fresh.checkup = CheckupState::NeverRun;
    let none = VjoyNeeds::default();
    assert!(!Fault::RequiredAway.shows(&fresh, &none));
    assert!(
        !Fault::VjoyHeld.shows(&fresh, &none),
        "a note only: nothing uses it"
    );
    assert!(!Fault::NotHidden.shows(&fresh, &none));
    assert!(Fault::VjoyMissing.shows(&fresh, &none));
    for seed in 1..300 {
        let p = Pretend::random_among(seed, |f| f.shows(&fresh, &none));
        assert_eq!(p, Pretend::random_among(seed, |f| f.shows(&fresh, &none)));
        for f in &p.faults {
            assert!(
                f.shows(&fresh, &none),
                "seed {seed}: {} shows nothing",
                f.name()
            );
        }
        let mut faked = fresh.clone();
        p.apply(&mut faked, &none);
        assert!(
            matches!(
                Report::evaluate(&faked, &none).switch_on(),
                SwitchOn::Refused { .. }
            ),
            "seed {seed} {:?}: no red shows",
            p.names()
        );
    }
}

/// The device `required_away` takes stays the same one. Ticked "Optional",
/// it goes gray; the fault never jumps to the next required device.
#[test]
fn the_pretend_device_away_stays_the_same_once_made_optional() {
    use sidestick_doctor::pretend::{Fault, Pretend};
    let pretend = Pretend {
        faults: [Fault::RequiredAway].into(),
        ..Pretend::default()
    };
    let mut f = healthy();
    pretend.apply(&mut f, &needs());
    assert!(!f.devices.used[0].online && f.devices.used[1].online);
    assert_eq!(
        line(&Report::evaluate(&f, &needs()), Group::Devices).status,
        Status::Red
    );
    // Ticked "Optional": the real facts change, the same device stays away, a gray note now.
    let mut f = healthy();
    f.devices.used[0].required = false;
    pretend.apply(&mut f, &needs());
    assert!(!f.devices.used[0].online && f.devices.used[1].online);
    let r = Report::evaluate(&f, &needs());
    assert_eq!(line(&r, Group::Devices).status, Status::Note);
    assert_eq!(r.switch_on(), SwitchOn::Go);
}

/// HidHide's window open ("busy", not "unreadable"): what was read last stands, with one grey
/// line; never read yet, the grey line takes the "unreadable" note's place.
#[test]
fn hidhide_busy_keeps_the_last_reading_with_a_grey_line() {
    let mut f = healthy();
    f.devices.used[1].hidden = Some(false);
    f.hidhide_busy = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [
            (Level::Gray, Problem::HidHideBusy),
            (Level::Red, Problem::NotHidden { device: dev(2) })
        ]
    );
    let mut f = healthy();
    f.hidhide = HidHideFacts::Unreadable;
    f.hidhide_busy = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Gray, Problem::HidHideBusy)]
    );
}

#[test]
fn hidhide_open_after_a_not_whitelisted_reading_says_so_at_the_same_level() {
    // HidHide closed late: whitelisted, HidHide left open; the reading from before still said "not
    // whitelisted". Said as "HidHide is still open", one card, at the level that holds first run.
    let mut f = healthy();
    f.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    let before = Report::evaluate(&f, &needs());
    let level = problems(&before, Check::Whitelisted)[0].0;
    f.hidhide_busy = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::Whitelisted),
        [(level, Problem::HidHideStillOpen)]
    );
    assert!(problems(&r, Check::DevicesHidden).is_empty());
}

#[test]
fn devices_not_set_up_are_two_yellow_cards_axes_on_devices_leds_on_leds_once_vjoy_and_hidhide_are_sorted()
 {
    let mut facts = healthy();
    facts.devices.need_axes = vec![dev(1), dev(2)];
    facts.devices.need_leds = vec![dev(2)];
    let r = Report::evaluate(&facts, &needs());
    assert_eq!(
        problems(&r, Check::DevicesSetUp),
        [(
            Level::Yellow,
            Problem::AxesToCalibrate {
                devices: vec![dev(1), dev(2)]
            }
        )]
    );
    assert_eq!(
        problems(&r, Check::LedsSetUp),
        [(
            Level::Yellow,
            Problem::LedsToSetUp {
                devices: vec![dev(2)]
            }
        )]
    );
    let l = line(&r, Group::Devices);
    assert_eq!((l.status, l.button), (Status::Yellow, Some(Button::Review)));
    assert_eq!(
        r.cards(Group::Devices)[0].helpers,
        [Helper::CalibrateAxes(vec![dev(1), dev(2)])]
    );
    // The LEDs on their own line.
    let l = line(&r, Group::Leds);
    assert_eq!((l.status, l.button), (Status::Yellow, Some(Button::Review)));
    assert_eq!(
        r.cards(Group::Leds)[0].helpers,
        [Helper::SetUpLeds(vec![dev(2)])]
    );
    // The LEDs alone: the devices' line has nothing.
    let mut leds_only = facts.clone();
    leds_only.devices.need_axes.clear();
    assert!(problems(&Report::evaluate(&leds_only, &needs()), Check::DevicesSetUp).is_empty());
    // Yellow never blocks: it's "you can fix this".
    assert_eq!(r.switch_on(), SwitchOn::Go);
    assert_eq!(r.summary().level, Level::Yellow);
    // vJoy missing: the devices' setup waits for it (the apps first, then the setup).
    let mut no_vjoy = facts.clone();
    no_vjoy.vjoy = VjoyFacts::NotInstalled;
    let r = Report::evaluate(&no_vjoy, &needs());
    assert_eq!(
        r.outcome(Check::DevicesSetUp),
        &Outcome::Waits(Check::VjoyInstalled)
    );
    assert_eq!(
        r.outcome(Check::LedsSetUp),
        &Outcome::Waits(Check::VjoyInstalled)
    );
    // Our exe not on HidHide's whitelist, or HidHide missing: it waits too.
    let mut not_listed = facts.clone();
    not_listed.hidhide = HidHideFacts::Read {
        active: true,
        whitelisted: false,
    };
    let r = Report::evaluate(&not_listed, &needs());
    assert_eq!(
        r.outcome(Check::DevicesSetUp),
        &Outcome::Waits(Check::Whitelisted)
    );
    assert_eq!(
        r.outcome(Check::LedsSetUp),
        &Outcome::Waits(Check::Whitelisted)
    );
    let mut no_hidhide = facts;
    no_hidhide.hidhide = HidHideFacts::NotInstalled;
    let r = Report::evaluate(&no_hidhide, &needs());
    assert_eq!(
        r.outcome(Check::DevicesSetUp),
        &Outcome::Waits(Check::Whitelisted)
    );
}

/// A launch probe past its time limit lands as a problem: vJoy red, HidHide orange, the
/// device listing red, the checks that need what's missing waiting.
#[test]
fn a_probe_that_didnt_answer_is_a_problem() {
    let mut f = healthy();
    f.vjoy = VjoyFacts::NoAnswer;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::VjoyInstalled),
        [(Level::Red, Problem::VjoyNoAnswer)]
    );
    assert_eq!(
        r.outcome(Check::VjoyFits),
        &Outcome::Waits(Check::VjoyInstalled)
    );
    assert!(matches!(r.switch_on(), SwitchOn::Refused { anyway: false }));

    let mut f = healthy();
    f.hidhide = HidHideFacts::NoAnswer;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::HidHideInstalled),
        [(Level::Orange, Problem::HidHideNoAnswer)]
    );
    assert_eq!(
        r.outcome(Check::Whitelisted),
        &Outcome::Waits(Check::HidHideInstalled)
    );
    assert_eq!(r.switch_on(), SwitchOn::Go, "the devices still work");

    let mut f = healthy();
    f.devices = DeviceFacts {
        unlisted: true,
        ..Default::default()
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Red, Problem::DevicesUnlisted)]
    );

    // Listed, but their details' reading hung: its own words, not "Windows didn't list",
    // orange: they work.
    let mut f = healthy();
    f.devices.no_answer = true;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Orange, Problem::DevicesNoAnswer)]
    );
    assert_eq!(r.switch_on(), SwitchOn::Go, "the devices work");

    // One used device missing from the listing: still said, red, beside the orange.
    let mut f = healthy();
    f.devices.no_answer = true;
    let missing = f.devices.used[0].id;
    f.devices.used[0].online = false;
    f.devices.used[0].plugged_in = false;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [
            (Level::Orange, Problem::DevicesNoAnswer),
            (
                Level::Red,
                Problem::DeviceOffline {
                    device: missing,
                    required: true,
                    doubt: false,
                }
            )
        ]
    );

    // HidHide read, but its settings never matched to the devices (their reading cut short): no "isn't hidden from
    // games" on a guess.
    let mut f = healthy();
    for d in &mut f.devices.used {
        d.hidden = None;
    }
    let r = Report::evaluate(&f, &needs());
    assert_eq!(problems(&r, Check::DevicesHidden), []);

    // HidHide hung, the devices read without its settings: their real findings, not a "didn't answer".
    let mut f = healthy();
    f.hidhide = HidHideFacts::NoAnswer;
    let r = Report::evaluate(&f, &needs());
    assert_eq!(problems(&r, Check::DevicesOnline), []);
}

/// A fixed finding's notification names its line ("vJoy: fixed"): every problem a fault shows sits on its check's line.
#[test]
fn every_problem_names_the_line_it_shows_on() {
    use sidestick_doctor::pretend::{Fault, Pretend};
    for fault in Fault::ALL {
        let mut f = healthy();
        let pretend = Pretend::parse(fault.name(), 0).unwrap();
        pretend.apply(&mut f, &needs());
        let r = Report::evaluate(&f, &needs());
        for (check, finding) in r.findings() {
            assert_eq!(
                sidestick_doctor::group_of(&finding.problem),
                check.group(),
                "{fault:?}: {:?}",
                finding.problem
            );
        }
    }
}

/// Every check has its section in the guide, where "Open the guide" lands (docs/guide/OUTLINE.md: "a test fails when a
/// check has no section").
#[test]
fn every_check_has_its_section_in_the_guide() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide");
    for check in sidestick_doctor::Check::ALL {
        let (page, anchor) = check.guide();
        let text = std::fs::read_to_string(dir.join(format!("{page}.md")))
            .unwrap_or_else(|e| panic!("{check:?}: no page {page}.md ({e})"));
        assert!(
            text.contains(&format!("{{ #{anchor} }}")),
            "{check:?}: no section {{ #{anchor} }} in {page}.md"
        );
    }
}

/// The add-ons' line (IDEAS.md "Step 1, PR 3", point 6): one row per add-on at its level, a gray note per
/// folder SideStick won't run, never a block at Switch on (its notifications: the app's `notices`).
#[test]
fn the_add_ons_rows_warn_and_never_block() {
    use sidestick_core::game::addon::{AddonState, FileWarning, Refusal};
    use sidestick_core::game::link::Quiet;
    use sidestick_core::setup::AddonProblem;
    let addon = |n: u128, state, required, missing: &[&str]| AddonFact {
        device: dev(n),
        game: format!("Game {n}"),
        required,
        state,
        missing: missing.iter().map(|s| s.to_string()).collect(),
        needs: None,
    };
    let mut f = healthy();
    f.addons.used = vec![
        addon(20, AddonState::Waiting, true, &[]),
        addon(21, AddonState::Stopped, true, &[]),
        addon(
            22,
            AddonState::Connected {
                quiet: Some(Quiet::NoData),
            },
            false,
            &[],
        ),
        addon(
            23,
            AddonState::Connected { quiet: None },
            true,
            &["gear is extended"],
        ),
        addon(
            24,
            AddonState::Connected {
                quiet: Some(Quiet::Loading),
            },
            true,
            &[],
        ),
        addon(25, AddonState::Idle, true, &[]),
        // Before the real try: orange when required; an optional one's a gray note, nothing asked at Switch on.
        addon(
            26,
            AddonState::FileWarning(FileWarning::PickGone),
            true,
            &[],
        ),
        addon(
            27,
            AddonState::FileWarning(FileWarning::PickGone),
            false,
            &[],
        ),
    ];
    f.addons.refused = vec![("other".into(), Refusal::NotOurs("someone".into()))];
    let pick_gone = || AddonProblem::FileWarning {
        file: String::new(),
        warning: FileWarning::PickGone,
    };
    let r = Report::evaluate(&f, &needs());
    let found: Vec<_> = (problems(&r, Check::Addons).into_iter())
        .map(|(level, p)| match p {
            Problem::Addon { device, what, .. } => (level, Some((device, what))),
            Problem::AddonFolder { .. } => (level, None),
            p => panic!("{p:?}"),
        })
        .collect();
    assert_eq!(
        found,
        [
            (Level::Gray, Some((dev(20), AddonProblem::Waits))),
            (Level::Red, Some((dev(21), AddonProblem::Stopped))),
            // Optional: orange where required is red.
            (Level::Orange, Some((dev(22), AddonProblem::NoData))),
            // Missing names: orange, required or not.
            (
                Level::Orange,
                Some((
                    dev(23),
                    AddonProblem::Missing(vec!["gear is extended".into()])
                ))
            ),
            (Level::Orange, Some((dev(26), pick_gone()))),
            (Level::Gray, Some((dev(27), pick_gone()))),
            (Level::Orange, None),
        ],
        "loading says nothing here, idle neither"
    );
    // An optional add-on's warning alone: a note, never an orange line (nothing asked at Switch on).
    let mut alone = healthy();
    alone.addons.used = vec![addon(
        27,
        AddonState::FileWarning(FileWarning::PickGone),
        false,
        &[],
    )];
    let r_alone = Report::evaluate(&alone, &needs());
    assert_eq!(line(&r_alone, Group::Addons).status, Status::Note);
    // Red, yet Switch on goes: the game starts after it.
    assert_eq!(r.switch_on(), sidestick_doctor::SwitchOn::Go);
    assert!(r.setup().found.is_empty(), "{:?}", r.setup().found);
    // Its line shows; the stopped one has its fix.
    assert!(
        r.lines()
            .iter()
            .any(|l| l.group == Group::Addons && l.status == Status::Red)
    );
    let stopped = r
        .cards(Group::Addons)
        .into_iter()
        .find(|c| c.finding.level == Level::Red)
        .unwrap();
    assert!(matches!(
        stopped.helpers.as_slice(),
        [sidestick_doctor::Helper::AddonStartAgain(_)]
    ));
}

#[test]
fn a_loupedeck_is_never_asked_to_be_hidden() {
    let mut f = healthy();
    f.devices.used.push(UsedDevice {
        hidden: Some(false),
        panel: true,
        ..used(3)
    });
    let r = Report::evaluate(&f, &needs());
    assert!(problems(&r, Check::DevicesHidden).is_empty());
    // HidHide off: it isn't counted among the devices games see.
    f.hidhide = HidHideFacts::Read {
        active: false,
        whitelisted: true,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesHidden),
        [(Level::Red, Problem::HidHideOff { devices: 2 })]
    );
}

#[test]
fn a_loupedeck_another_app_holds_is_said_so_not_offline() {
    let mut f = healthy();
    for (n, required) in [(3, true), (4, false)] {
        f.devices.used.push(UsedDevice {
            required,
            online: false,
            panel: true,
            busy: Some(HeldBy::Logitech),
            ..used(n)
        });
    }
    let busy = |n, required| Problem::DeviceBusy {
        device: dev(n),
        required,
        by: HeldBy::Logitech,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Red, busy(3, true)), (Level::Gray, busy(4, false))]
    );
    assert_eq!(r.switch_on(), SwitchOn::Refused { anyway: true });
}

/// With no profile yet, a held Loupedeck is said too: nothing else tells a new user why it does nothing.
#[test]
fn a_held_loupedeck_no_profile_uses_is_said_all_the_same() {
    let mut f = healthy();
    f.devices.held_unused = vec![(dev(3), HeldBy::Other)];
    let busy = Problem::DeviceBusy {
        device: dev(3),
        required: false,
        by: HeldBy::Other,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [(Level::Gray, busy.clone())],
        "the profile's own devices are fine"
    );
    assert_eq!(r.switch_on(), SwitchOn::Go);
    f.devices.used.clear();
    let r = Report::evaluate(&f, &needs());
    assert_eq!(problems(&r, Check::DevicesOnline), [(Level::Orange, busy)]);
}

/// One like it is plugged in, for the user to say on its card: the same levels as offline, told apart so its words don't ask
/// "plugged in?".
#[test]
fn a_device_in_doubt_is_offline_with_its_own_words() {
    let mut f = healthy();
    for (n, required) in [(3, true), (4, false)] {
        f.devices.used.push(UsedDevice {
            required,
            online: false,
            doubt: true,
            ..used(n)
        });
    }
    let offline = |n, required| Problem::DeviceOffline {
        device: dev(n),
        required,
        doubt: true,
    };
    let r = Report::evaluate(&f, &needs());
    assert_eq!(
        problems(&r, Check::DevicesOnline),
        [
            (Level::Red, offline(3, true)),
            (Level::Gray, offline(4, false))
        ]
    );
}
