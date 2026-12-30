//! The severity rules, one function per check (DESIGN.md "The doctor (Valentino)", point 2): red blocks On,
//! orange warns, a note informs; only what the active profile uses can block.

use crate::check::Check;
use crate::facts::{
    CheckupState, Facts, HidHideFacts, LAST_LEGACY_VJOY, LedKind, UsedDevice, VjoyFacts, VjoyNeeds,
};
use crate::problem::{Finding, Level, Problem, Wait};

fn red(problem: Problem) -> Finding {
    Finding {
        level: Level::Red,
        problem,
    }
}

fn orange(problem: Problem) -> Finding {
    Finding {
        level: Level::Orange,
        problem,
    }
}

fn yellow(problem: Problem) -> Finding {
    Finding {
        level: Level::Yellow,
        problem,
    }
}

fn note(problem: Problem) -> Finding {
    Finding {
        level: Level::Gray,
        problem,
    }
}

/// Windows lists the device but DirectInput can't see it, and HidHide is what hides it from us: reported by
/// [`Check::Whitelisted`], not as offline.
pub(crate) fn hidden_from_us(facts: &Facts, d: &UsedDevice) -> bool {
    if d.online || !d.plugged_in {
        return false;
    }
    match facts.hidhide {
        HidHideFacts::Unreadable => true,
        HidHideFacts::Read {
            active: true,
            whitelisted: false,
        } => d.hidden == Some(true),
        _ => false,
    }
}

/// What `check` finds. A check whose dependency fails isn't asked (it waits).
/// The waits that kept coming this session (the app counts them: [`Facts::waits_kept`]), those `on` this line.
fn kept<'a>(
    facts: &'a Facts,
    on: impl Fn(Wait) -> bool + 'a,
) -> impl Iterator<Item = Finding> + 'a {
    (facts.waits_kept.iter())
        .filter(move |k| on(k.0))
        .map(|&(wait, times, secs)| orange(Problem::WaitsKeepComing { wait, times, secs }))
}

pub(crate) fn run(check: Check, facts: &Facts, needs: &VjoyNeeds) -> Vec<Finding> {
    let used = &facts.devices.used;
    match check {
        // Until it ends, no "anyway" (go / no-go's `VJoyChanging`, folded in).
        Check::VjoyChanging => match facts.vjoy_changing {
            true => vec![red(Problem::VjoyChanging)],
            false => vec![],
        },
        Check::VjoyInstalled => match facts.vjoy {
            VjoyFacts::NotInstalled => vec![red(Problem::VjoyMissing)],
            // Its other checks wait: nothing is known of its devices.
            VjoyFacts::NoAnswer => vec![red(Problem::VjoyNoAnswer)],
            VjoyFacts::Disabled => vec![red(Problem::VjoyDisabled)],
            VjoyFacts::Mismatch { dll, driver } => vec![red(Problem::VjoyMismatch { dll, driver })],
            VjoyFacts::Ready { .. } => vec![],
        },
        Check::VjoyFork => match facts.vjoy {
            VjoyFacts::Ready { driver, .. } if driver <= LAST_LEGACY_VJOY => {
                vec![orange(Problem::VjoyLegacy { driver })]
            }
            _ => vec![],
        },
        Check::VjoyFree => {
            let VjoyFacts::Ready { devices, .. } = &facts.vjoy else {
                return vec![];
            };
            // One the profile doesn't use: yellow (two programs going after the
            // same driver is asking for trouble).
            devices
                .iter()
                .filter_map(|(id, d)| {
                    let used = needs.0.contains_key(id);
                    let problem = Problem::VjoyHeld {
                        device: *id,
                        holder: d.held_by.clone()?,
                        used,
                    };
                    Some(match used {
                        true => red(problem),
                        false => yellow(problem),
                    })
                })
                .collect()
        }
        Check::VjoyFits => {
            let VjoyFacts::Ready { devices, .. } = &facts.vjoy else {
                return vec![];
            };
            let mut found = Vec::new();
            for (id, need) in &needs.0 {
                let Some(have) = devices.get(id) else {
                    found.push(red(Problem::VjoyDeviceMissing { device: *id }));
                    continue;
                };
                let axes: Vec<_> = need.axes.difference(&have.axes).copied().collect();
                let buttons = (need.buttons > have.buttons).then_some(need.buttons);
                let hats = (need.hats > have.hats).then_some(need.hats);
                if !axes.is_empty() || buttons.is_some() || hats.is_some() {
                    found.push(red(Problem::VjoyTooSmall {
                        device: *id,
                        axes,
                        buttons,
                        hats,
                    }));
                }
            }
            found
        }
        Check::HidHideInstalled => match facts.hidhide {
            // Red: without it the game sees both the device and vJoy.
            HidHideFacts::NotInstalled => vec![red(Problem::HidHideMissing)],
            HidHideFacts::Stopped => vec![red(Problem::HidHideStopped)],
            // Orange: the devices still work, only their hiding is unknown; its other checks wait.
            HidHideFacts::NoAnswer => vec![orange(Problem::HidHideNoAnswer)],
            _ => vec![],
        },
        Check::Whitelisted => match facts.hidhide {
            HidHideFacts::Read {
                active,
                whitelisted: false,
            } => {
                // Red only when it actually hides a used device from us (listed by Windows, unseen by
                // DirectInput): a device we see anyway says our reading of the whitelist was wrong, an orange
                // then. With no device used (a new user's start), any game controller hidden from us blocks: else
                // the user lands on an empty home with nothing saying why.
                let blocking = active
                    && (used.iter().any(|d| hidden_from_us(facts, d))
                        || (used.is_empty() && facts.devices.hidden_from_us > 0));
                // HidHide's window open: the reading is from before it opened, the user may be fixing it right now.
                let problem = match facts.hidhide_busy {
                    true => Problem::HidHideStillOpen,
                    false => Problem::NotWhitelisted { blocking },
                };
                vec![if blocking {
                    red(problem)
                } else {
                    orange(problem)
                }]
            }
            // Never dependent on reading HidHide: caught another way, device by device.
            HidHideFacts::Unreadable => used
                .iter()
                .filter(|d| hidden_from_us(facts, d))
                .map(|d| red(Problem::HiddenFromUs { device: d.id }))
                .collect(),
            _ => vec![],
        },
        // HidHide's window open: what was read last stands, with one quiet grey line.
        Check::DevicesHidden if facts.hidhide_busy => {
            // Not whitelisted when it opened: the whitelist's card says HidHide is open already.
            let still_open = matches!(
                facts.hidhide,
                HidHideFacts::Read {
                    active: true,
                    whitelisted: false
                }
            );
            let mut found = match still_open {
                true => vec![],
                false => vec![note(Problem::HidHideBusy)],
            };
            if matches!(facts.hidhide, HidHideFacts::Read { .. }) {
                let read = Facts {
                    hidhide_busy: false,
                    ..facts.clone()
                };
                found.extend(run(Check::DevicesHidden, &read, needs));
            }
            found
        }
        Check::DevicesHidden => match facts.hidhide {
            HidHideFacts::Unreadable => vec![note(Problem::HidHideUnreadable)],
            // HidHide off: one card for them all (one app to set up, one card), red.
            // No device used (first run, no profile yet): the game controllers we see count (D26).
            HidHideFacts::Read { active: false, .. } => {
                let devices = match used.is_empty() {
                    true => facts.devices.controllers,
                    false => used.iter().filter(|d| d.online && !d.panel).count(),
                };
                match devices {
                    0 => vec![],
                    devices => vec![red(Problem::HidHideOff { devices })],
                }
            }
            HidHideFacts::Read { active: true, .. } => used
                .iter()
                // Only one known not hidden: unknown (HidHide's settings not matched, the devices' reading cut short)
                // says nothing (never a false "isn't hidden from games").
                .filter(|d| d.online && !d.panel && d.hidden == Some(false))
                // Red; only a sure reading, Bluetooth paths read too (D27).
                .map(|d| match facts.devices.hiding_unsure {
                    true => orange(Problem::NotHidden { device: d.id }),
                    false => red(Problem::NotHidden { device: d.id }),
                })
                .collect(),
            HidHideFacts::NotInstalled | HidHideFacts::Stopped | HidHideFacts::NoAnswer => vec![],
        },
        Check::BindingsRead => facts.bindings.iter().cloned().map(red).collect(),
        // No listing: one red card, not every device offline.
        Check::DevicesOnline if facts.devices.unlisted => vec![red(Problem::DevicesUnlisted)],
        // Their details' reading hung, the listing in: orange (they work), and what the listing knows still said (a
        // device used and not listed), as offline: hidden from us can't be told without the reading.
        Check::DevicesOnline => (facts.devices.no_answer)
            .then(|| orange(Problem::DevicesNoAnswer))
            .into_iter()
            .chain(
                used.iter()
                    .filter(|d| !d.online && !hidden_from_us(facts, d))
                    .map(|d| {
                        let (device, required) = (d.id, d.required);
                        let problem = match d.busy {
                            Some(by) => Problem::DeviceBusy {
                                device,
                                required,
                                by,
                            },
                            None => Problem::DeviceOffline {
                                device,
                                required,
                                doubt: d.doubt,
                            },
                        };
                        // Optional: a gray note, no question at Switch on, the tray's color kept (pedals in
                        // a drawer would ask at every Switch on); leaving during a session is the engine's orange notice.
                        match (d.required, d.recent) {
                            (false, _) => note(problem),
                            (true, false) => red(problem),
                            (true, true) => orange(problem),
                        }
                    }),
            )
            // Held by another program, used by nothing: a user with no device in a profile yet has to know, for the others it's
            // a gray note.
            .chain(facts.devices.held_unused.iter().map(|&(device, by)| {
                let problem = Problem::DeviceBusy {
                    device,
                    required: false,
                    by,
                };
                match used.is_empty() {
                    true => orange(problem),
                    false => note(problem),
                }
            }))
            // Plugged in but hidden from us: HidHide's card has the fix (red there); here one orange line pointing at
            // it, not "offline". With no device used (a new user's start), the game controllers hidden from us.
            .chain({
                let devices = match used.is_empty() {
                    true => facts.devices.hidden_from_us,
                    false => used.iter().filter(|d| hidden_from_us(facts, d)).count(),
                };
                (devices > 0).then(|| orange(Problem::DevicesOutOfSight { devices }))
            })
            .collect(),
        // Postponed while they drive nothing the profile requires; a no-go if they do: we don't know which one
        // drives that part of the profile.
        Check::DevicesDistinct => (facts.devices.identical.iter())
            .map(|s| {
                let problem = Problem::IdenticalDevices {
                    product: s.product.clone(),
                    count: s.count,
                    leds: s.leds,
                    twin: s.twin,
                };
                if s.drives_required {
                    red(problem)
                } else {
                    orange(problem)
                }
            })
            .collect(),
        Check::DevicesSteady => (facts.devices.dropouts.iter())
            .map(|&(device, times)| orange(Problem::Dropouts { device, times }))
            .chain(kept(facts, |w| {
                matches!(w, Wait::DevicesUnlisted | Wait::DevicesNoAnswer)
            }))
            .collect(),
        Check::VjoySteady => kept(facts, |w| w == Wait::VjoyNoAnswer).collect(),
        Check::HidHideSteady => kept(facts, |w| w == Wait::HidHideNoAnswer).collect(),
        // Yellow: it works as set, "you can fix this"; a skipped axis keeps it (that's
        // allowed but still reminded). Two setups, never chained, each card walking its
        // devices in turn: the axes on the devices' line, the LEDs on the LEDs' line.
        Check::DevicesSetUp => {
            let d = &facts.devices;
            // Just whitelisted: the devices are on their way, the cards would come a few seconds later.
            if d.arriving > 0 {
                return vec![note(Problem::DevicesArriving)];
            }
            (!d.need_axes.is_empty())
                .then(|| Finding {
                    level: Level::Yellow,
                    problem: Problem::AxesToCalibrate {
                        devices: d.need_axes.clone(),
                    },
                })
                .into_iter()
                .collect()
        }
        // The devices on their way: the devices' line says so, this one waits quietly with them.
        Check::LedsSetUp => {
            let d = &facts.devices;
            (d.arriving == 0 && !d.need_leds.is_empty())
                .then(|| Finding {
                    level: Level::Yellow,
                    problem: Problem::LedsToSetUp {
                        devices: d.need_leds.clone(),
                    },
                })
                .into_iter()
                .collect()
        }
        Check::LedInterfaces => (facts.leds.interfaces.iter())
            .filter_map(|i| {
                let (product, usb) = (i.product.clone(), i.usb);
                match i.kind {
                    LedKind::Known => None,
                    // Hidden until SideStick drives standard LEDs ("Not in our
                    // library, but they work" isn't true yet). `Problem::LedStandard` and its words wait for then.
                    LedKind::Standard => None,
                    LedKind::Unknown if i.asked => Some(note(Problem::LedUnknown {
                        product,
                        usb,
                        ask: false,
                    })),
                    LedKind::Unknown => Some(orange(Problem::LedUnknown {
                        product,
                        usb,
                        ask: true,
                    })),
                }
            })
            .collect(),
        Check::LedVendorTools => (facts.leds.vendor_tools.iter())
            .map(|p| orange(Problem::LedVendorTool { program: p.clone() }))
            .collect(),
        // One row per add-on the profile uses, at its level (`AddonProblem::level`), and an orange
        // one per folder SideStick won't run.
        Check::Addons => (facts.addons.used.iter())
            .filter_map(|a| {
                let what = a.state.problem(&a.missing, a.needs.as_deref())?;
                Some(Finding {
                    level: what.level(a.required),
                    problem: Problem::Addon {
                        device: a.device,
                        game: a.game.clone(),
                        what,
                    },
                })
            })
            // Orange: it most likely got there by mistake, "Delete it".
            .chain((facts.addons.refused.iter()).map(|(folder, why)| {
                orange(Problem::AddonFolder {
                    folder: folder.clone(),
                    why: why.clone(),
                })
            }))
            .collect(),
        // Never needed, and it breaks the single copy (K1).
        Check::AppElevated => match facts.admin.app {
            true => vec![orange(Problem::AppElevated)],
            false => vec![],
        },
        // Not when we run as admin ourselves: our keys reach it then. Windows not saying: it may.
        Check::GameElevated => match &facts.admin.game {
            Some(game) if !facts.admin.app && game.elevated != Some(false) => {
                vec![orange(Problem::GameElevated {
                    game: game.name.clone(),
                    sure: game.elevated.is_some(),
                })]
            }
            _ => vec![],
        },
        // Orange while its "What happened" block shows; a gray note once seen, or for a session that just ended badly.
        Check::LastSession => match facts.last_session {
            Some(s) if s.has_block() => vec![orange(Problem::LastSession(s))],
            Some(s) => vec![note(Problem::LastSession(s))],
            None => vec![],
        },
        Check::Checkup => match facts.checkup {
            CheckupState::NeverRun => vec![note(Problem::CheckupNotRun)],
            CheckupState::Later => vec![note(Problem::CheckupLater)],
            CheckupState::Done => vec![],
        }
        .into_iter()
        .chain(facts.checkup_found.iter().cloned())
        .collect(),
    }
}
