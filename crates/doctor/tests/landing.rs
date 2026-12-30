//! The light check as its facts come in (DESIGN.md "GUI", "Loading at launch"): a group's row, once landed, is the
//! whole check's row, whatever the facts still to come say.

use std::collections::BTreeMap;

use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::output::{Output, VJoyButton, VJoyId};
use sidestick_doctor::facts::*;
use sidestick_doctor::landing::{GroupReads, landing};
use sidestick_doctor::pretend::Pretend;
use sidestick_doctor::{Fact, Gathered, Group, Report, Told, light_check_on};
use uuid::Uuid;

fn dev(n: u128) -> DeviceId {
    DeviceId(Uuid::from_u128(n))
}

fn used(n: u128, online: bool, hidden: Option<bool>) -> UsedDevice {
    UsedDevice {
        doubt: false,
        panel: false,
        busy: None,
        id: dev(n),
        required: true,
        online,
        plugged_in: true,
        hidden,
        recent: false,
    }
}

fn vjoy_device(held: bool) -> VjoyDevice {
    VjoyDevice {
        axes: Axis::ALL.into_iter().collect(),
        buttons: 32,
        hats: 4,
        held_by: held.then(|| Holder {
            pid: Some(1),
            program: Some("joystick_gremlin.exe".into()),
        }),
    }
}

fn told() -> Told {
    Told {
        bindings: None,
        waits_kept: Vec::new(),
        addons: Default::default(),
        needs: VjoyNeeds::from_outputs([Output::VJoyButton(VJoyButton {
            device: VJoyId(1),
            button: 12,
        })]),
        checkup: CheckupState::Done,
        checkup_found: vec![],
        vjoy_changing: false,
    }
}

/// A few of each kind, the ones the rules tell apart.
fn vjoys() -> Vec<VjoyFacts> {
    vec![
        VjoyFacts::NotInstalled,
        VjoyFacts::NoAnswer,
        VjoyFacts::Ready {
            driver: 0x222,
            devices: BTreeMap::from([(VJoyId(1), vjoy_device(false))]),
        },
        VjoyFacts::Ready {
            driver: 0x219,
            devices: BTreeMap::from([(VJoyId(1), vjoy_device(true))]),
        },
    ]
}

fn hidhides() -> Vec<(HidHideFacts, bool)> {
    let read = |active, whitelisted| HidHideFacts::Read {
        active,
        whitelisted,
    };
    vec![
        (HidHideFacts::NotInstalled, false),
        (read(true, true), false),
        (read(true, false), false),
        (read(false, true), false),
        (HidHideFacts::Unreadable, false),
        (HidHideFacts::NoAnswer, false),
        (read(true, false), true),
    ]
}

fn devices() -> Vec<DeviceFacts> {
    vec![
        DeviceFacts::default(),
        DeviceFacts {
            used: vec![used(1, true, Some(true)), used(2, true, Some(false))],
            need_axes: vec![dev(1)],
            need_leds: vec![dev(2)],
            ..Default::default()
        },
        DeviceFacts {
            // Plugged in, unseen, hidden: hidden from us when we're off the whitelist, offline otherwise.
            used: vec![used(1, false, Some(true)), used(2, true, None)],
            hidden_from_us: 1,
            ..Default::default()
        },
        DeviceFacts {
            unlisted: true,
            ..Default::default()
        },
        DeviceFacts {
            no_answer: true,
            ..Default::default()
        },
    ]
}

fn leds() -> Vec<LedFacts> {
    vec![
        LedFacts::default(),
        LedFacts {
            interfaces: vec![LedInterface {
                product: "Mystery panel".into(),
                usb: (1, 2),
                kind: LedKind::Unknown,
                asked: false,
            }],
            vendor_tools: vec!["VPC_LED_Control.exe".into()],
        },
    ]
}

fn admins() -> Vec<AdminFacts> {
    vec![
        AdminFacts::default(),
        AdminFacts {
            app: true,
            game: None,
        },
        AdminFacts {
            app: false,
            game: Some(GameFacts {
                name: "StarCitizen.exe".into(),
                elevated: Some(true),
            }),
        },
    ]
}

/// A crash not seen yet.
fn crash() -> Option<sidestick_core::setup::LastSession> {
    Some(sidestick_core::setup::LastSession {
        end: sidestick_core::setup::LastEnd::Crashed {
            cause: None,
            more: 0,
        },
        seen: false,
    })
}

/// Every mix of the kinds above.
fn every_setup() -> Vec<Gathered> {
    let mut all = Vec::new();
    for vjoy in vjoys() {
        for hidhide in hidhides() {
            for devices in devices() {
                for leds in leds() {
                    for admin in admins() {
                        for crashed in [None, crash()] {
                            all.push(Gathered {
                                vjoy: Some(vjoy.clone()),
                                hidhide: Some(hidhide.clone()),
                                devices: Some(devices.clone()),
                                leds: Some(leds.clone()),
                                admin: Some(admin.clone()),
                                last_session: Some(crashed),
                            });
                        }
                    }
                }
            }
        }
    }
    all
}

/// Only these kinds of `all` in.
fn only(all: &Gathered, facts: &[Fact]) -> Gathered {
    let keep = |f| facts.contains(&f);
    Gathered {
        vjoy: all.vjoy.clone().filter(|_| keep(Fact::Vjoy)),
        hidhide: all.hidhide.clone().filter(|_| keep(Fact::HidHide)),
        devices: all.devices.clone().filter(|_| keep(Fact::Devices)),
        leds: all.leds.clone().filter(|_| keep(Fact::Leds)),
        admin: all.admin.clone().filter(|_| keep(Fact::Admin)),
        last_session: all.last_session.filter(|_| keep(Fact::LastSession)),
    }
}

/// What a row shows: its line, its cards and the facts its words read.
fn row(report: &Report, group: Group) -> String {
    let cards: Vec<_> = (report.cards(group).into_iter())
        .map(|c| (c.check, c.finding.clone()))
        .collect();
    let f = &report.facts;
    let words = match group {
        Group::Vjoy => format!("{:?}", f.vjoy),
        Group::HidHide => format!("{:?}", f.hidhide),
        Group::Devices => format!("{:?}", f.devices.used),
        _ => String::new(),
    };
    format!("{:?} {cards:?} {words}", report.line(group))
}

#[test]
fn a_landed_row_is_the_whole_checks_row() {
    let told = told();
    for all in every_setup() {
        let whole = light_check_on(all.facts(&told), &told, None, |_| {});
        for group in Group::ALL {
            let reads: Vec<Fact> = group.reads().into_iter().collect();
            let partial = only(&all, &reads);
            assert!(partial.landed(group), "{group:?} lands on what it reads");
            let now = landing(&partial, &told, |_| {});
            assert!(now.landed(group));
            assert_eq!(
                row(&now.report, group),
                row(&whole, group),
                "{group:?} changed after it landed (reads {reads:?}) on {all:?}"
            );
        }
    }
}

#[test]
fn the_landing_order_follows_the_facts() {
    let reads = |g: Group| g.reads().into_iter().collect::<Vec<_>>();
    assert_eq!(reads(Group::Vjoy), [Fact::Vjoy]);
    assert_eq!(reads(Group::Administrator), [Fact::Admin]);
    assert_eq!(reads(Group::LastSession), [Fact::LastSession]);
    // HidHide's red reads the devices (it hides one we use).
    assert_eq!(reads(Group::HidHide), [Fact::HidHide, Fact::Devices]);
    // The devices' setup waits for vJoy and HidHide.
    assert_eq!(
        reads(Group::Devices),
        [Fact::Vjoy, Fact::HidHide, Fact::Devices]
    );
    assert_eq!(
        reads(Group::Leds),
        [Fact::Vjoy, Fact::HidHide, Fact::Devices, Fact::Leds]
    );
    // vJoy, HidHide, the administrator and the last session in, the device map's look not yet.
    let early = Gathered {
        vjoy: Some(VjoyFacts::NotInstalled),
        hidhide: Some((HidHideFacts::NotInstalled, false)),
        admin: Some(AdminFacts::default()),
        last_session: Some(None),
        ..Default::default()
    };
    let now = landing(&early, &told(), |_| {});
    assert_eq!(
        now.landed,
        [
            Group::Bindings,
            Group::Vjoy,
            // Told by the app: in at once.
            Group::Addons,
            Group::Administrator,
            Group::LastSession,
            Group::Checkup
        ]
    );
    assert!(!early.complete());
}

#[test]
fn the_pretend_switchs_faults_land_with_their_row() {
    let told = told();
    let faults = Pretend::parse("no_vjoy,not_whitelisted,required_away,crashed", 0).unwrap();
    let all = every_setup()
        .into_iter()
        .find(|g| {
            g.hidhide == Some((HidHideFacts::NotInstalled, false))
                && g.devices.as_ref().is_some_and(|d| d.used.len() == 2)
                && g.last_session == Some(None)
        })
        .unwrap();
    let whole = light_check_on(all.facts(&told), &told, None, |f| {
        faults.apply(f, &told.needs)
    });
    for group in Group::ALL {
        let reads: Vec<Fact> = group.reads().into_iter().collect();
        let now = landing(&only(&all, &reads), &told, |f| faults.apply(f, &told.needs));
        assert_eq!(row(&now.report, group), row(&whole, group), "{group:?}");
    }
}

#[test]
fn every_probe_asked_gives_the_old_light_check() {
    let told = told();
    for all in every_setup().into_iter().step_by(7) {
        assert!(all.complete());
        let facts = all.facts(&told);
        assert_eq!(
            light_check_on(facts.clone(), &told, None, |_| {}),
            Report::evaluate(&facts, &told.needs)
        );
    }
}
