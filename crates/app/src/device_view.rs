//! The device view for the GUI (read-only; DESIGN.md "GUI": device view, modes and layers): built by the
//! controller for one [`Look`] (mode › device › input) from a profile and the bindings. The GUI only shows it.
//!
//! The mode lens (Off): looking through a mode, an input's stack is the one of the first mode up the tree that
//! has one ([`Profile::lens`]), as the engine picks with that mode alone active.

use std::collections::{BTreeSet, HashMap};

use sidestick_core::axis::Curve;
use sidestick_core::bindings::Bindings;
use sidestick_core::game::{GameInput, GameInputs};
use sidestick_core::input::{Control, DeviceId, InputRef};
use sidestick_core::led::{DeviceLed, KeyPart};
use sidestick_core::modifier::{Modifier, ModifierKind};
use sidestick_core::profile::{
    ActionKind, AxisTarget, LedTarget, ModeId, Profile, Stack, Switch, merge_index, merge_input,
    zone_input, zone_of,
};
use sidestick_core::screen::DeviceScreen;
use sidestick_core::stack_edit::StackAt;
use sidestick_core::stepped::{SteppedSpec, stepped_input, stepped_of};
use sidestick_core::travel::shown_range;
use sidestick_gui::model::{
    ActionLine, AxisChoice, CurveKind, DeviceTab, DeviceView, Driver, GameLine, GameName, Group,
    How, InputLine, LedCalled, Look, MergeLine, MergeTag, ModeLine, ModeRef, MovedLine, NameCheck,
    NumberZone, Piece, SharedLine, StackBlock, StackView, SteppedLine, SteppedRole, SteppedTag,
    Summary, SwitchKind, SwitchLine, Target, TrimLine, UnitCheck, UnitWords, UseInput, UseLine,
    ZoneBlock,
};

/// An add-on in the folder, for its tab: its list in its own order and its game.
pub struct AddonSeed {
    pub seed: GameInputs,
    pub game: String,
    /// Its game's short name ("MSFS"), as its list says it: beside its inputs, where room is short.
    pub short: String,
    /// Its list's names by key ("engine-count" → "Engine count"): its values', states' and numbers'.
    pub names: std::collections::HashMap<String, String>,
    /// Its states marked `plain` (their values read alone in an entry), by key.
    pub plain: std::collections::HashSet<String>,
    /// Its states marked `game_states_only` (left out of its list on the actions page unless a stack reads them), by key.
    pub states_only: std::collections::HashSet<String>,
}

/// The view for `look`. `profile`: the one Switch on starts with (None: no profile yet, only the devices).
/// `order`: the engine's modes now (its search order, by hidden ID), followed while `look.live` (live views step 5).
/// `addons`: the add-ons in the folder, a tab each after the devices. `here`: this PC's vJoy devices, for a new output's place.
pub fn build(
    profile: Option<&Profile>,
    bindings: &Bindings,
    look: Look,
    order: &[sidestick_core::profile::ItemId],
    addons: &[AddonSeed],
    addon_commands: &std::sync::Arc<Vec<sidestick_gui::model::AddonCommands>>,
    here: &sidestick_core::stack_edit::ThisPc,
) -> DeviceView {
    let empty = Profile::default();
    let p = profile.unwrap_or(&empty);
    let members = p.members();
    let mut devices: Vec<DeviceTab> = bindings
        .devices
        .iter()
        .map(|b| DeviceTab {
            id: b.id,
            label: b.label.clone(),
            color: crate::bindings::color(bindings, b.id),
            used: members.contains(&b.id),
            buttons: b.fingerprint.buttons,
            hats: b.fingerprint.hats,
            stacked: {
                let mut n: Vec<Control> = (p.stacks.iter())
                    .filter(|s| s.input.device == b.id)
                    .map(|s| s.input.control)
                    .filter(|c| !matches!(c, Control::Axis(_)))
                    .collect();
                n.sort_unstable();
                n.dedup();
                n
            },
            addon: None,
            signature: None,
            short: String::new(),
        })
        .collect();
    // Only the profile's devices (adding one is home's job, and an unused card doesn't open).
    devices.retain(|d| d.used);
    devices.sort_by_key(|d| !d.used);
    // The add-ons: every one in the folder (its card opens its view), then a game the profile reads with no add-on
    // here. Its inputs in its list's order, the profile's own names after.
    let mut games: Vec<GameInputs> = p.games.clone();
    for a in addons {
        if !games.iter().any(|g| g.device == a.seed.device) {
            games.push(a.seed.clone());
        }
    }
    let addon_of = |id: DeviceId| addons.iter().find(|a| a.seed.device == id);
    let mut shown_games: Vec<&GameInputs> = (addons.iter())
        .filter_map(|a| games.iter().find(|g| g.device == a.seed.device))
        .collect();
    shown_games.extend(games.iter().filter(|g| addon_of(g.device).is_none()));
    for g in shown_games {
        let sig = &g.signature;
        devices.push(DeviceTab {
            id: g.device,
            label: bindings.addon_labels.get(sig).cloned().unwrap_or_default(),
            color: (bindings.addons.get(sig).copied())
                .unwrap_or_else(|| crate::bindings::color(bindings, g.device)),
            used: p.addons().contains(&g.device),
            buttons: 0,
            hats: 0,
            // Every state's value: the conditions editor's "+ Condition" lists them all.
            stacked: (1..=g.states.len())
                .map(|n| Control::Button(u16::try_from(n).unwrap_or(u16::MAX)))
                .collect(),
            addon: Some(addon_of(g.device).map_or_else(|| sig.clone(), |a| a.game.clone())),
            short: addon_of(g.device).map_or_else(|| sig.clone(), |a| a.short.clone()),
            signature: Some(sig.clone()),
        });
    }
    let game_lines = game_lines(&games, addons);
    // A mode of the tree or a game state's config (its lens: that config over Default).
    let place = |key: sidestick_core::profile::ItemId| p.mode_of_key(key);
    // Following the devices: the engine's order, its top layer as the mode looked through (Copy goes there).
    let live: Vec<ModeId> = if look.live {
        order.iter().filter_map(|&k| place(k)).collect()
    } else {
        Vec::new()
    };
    let mode = (live.first().copied())
        .or_else(|| look.mode.and_then(place))
        .unwrap_or(p.start_mode);
    let device = look
        .device
        .filter(|d| devices.iter().any(|t| t.used && t.id == *d))
        .or_else(|| devices.iter().find(|t| t.used).map(|t| t.id));
    let mut lens = Lens::new(p, bindings, mode);
    lens.commands = addon_commands.as_slice();
    lens.addons = addons;
    if !live.is_empty() {
        lens.order = live;
    }
    // What the device has now (None: not bound, nothing known): an input of the profile not in it is gone (D11).
    let has = device.and_then(|d| own_controls(bindings, d));
    let gone = |control: Control| has.as_ref().is_some_and(|h| !h.contains(&control));
    // An axis its setup ignores (H25): grayed and tagged.
    let ignored = |control: Control| match (control, device.and_then(|d| bindings.get(d))) {
        (Control::Axis(a), Some(b)) => {
            b.calibration.get(&a) == Some(&sidestick_core::calibration::AxisSetupState::Ignored)
        }
        _ => false,
    };
    let inputs: Vec<InputLine> = device
        .map(|d| {
            controls(p, bindings, d, &games, addons)
                .into_iter()
                .map(move |c| (d, c))
        })
        .into_iter()
        .flatten()
        .map(|(device, control)| {
            let Shown {
                input: shown,
                merge,
                stepped,
            } = lens.shown(InputRef { device, control });
            let (from, stacks) = lens.stacks(shown);
            InputLine {
                control,
                from: from.map(|m| lens.mode_ref(m)),
                summary: summary(&lens, &stacks),
                // A button's line says what it moves; the merge above that shows on its stack.
                merge: merge.filter(|_| stepped.is_none()),
                stepped,
                moves: lens.kinds_moved(InputRef { device, control }),
                gone: gone(control),
                ignored: ignored(control),
            }
        })
        .collect();
    let input = look
        .input
        .filter(|c| inputs.iter().any(|i| i.control == *c))
        .or_else(|| inputs.iter().find(|i| i.from.is_some()).map(|i| i.control))
        .or_else(|| inputs.first().map(|i| i.control));
    let reading = device
        .zip(input)
        .and_then(|(device, control)| p.reading(lens.shown(InputRef { device, control }).input));
    // The axis shown: a button's own, moved by steps, too.
    let splits = (device.zip(input))
        .map(|(device, control)| lens.shown(InputRef { device, control }).input)
        .filter(|input| matches!(input.control, Control::Axis(_)))
        .map_or_else(Vec::new, |input| {
            let at = |block| StackAt { mode, input, block };
            let own = |s: &&Stack| s.input == input && s.mode == mode;
            let blocks = p.stacks.iter().filter(own).count().max(1);
            (0..blocks).map(|b| p.split_start(at(b), here)).collect()
        });
    // The vJoy device a new action on the input goes to: a cycle's first vJoy row, when it has none.
    let vjoy_for = device
        .zip(input)
        .map(|(device, control)| p.pick_vjoy(lens.shown(InputRef { device, control }).input, here));
    let stack = device.zip(input).and_then(|(device, control)| {
        let Shown {
            input,
            merge,
            stepped,
        } = lens.shown(InputRef { device, control });
        let (from, stacks) = lens.stacks(input);
        Some(StackView {
            control,
            input,
            merge,
            stepped,
            gone: gone(control),
            from: lens.mode_ref(from?),
            blocks: stacks
                .iter()
                .enumerate()
                .map(|(n, s)| lens.block(s, input, n))
                .collect(),
        })
    });
    let mut view = DeviceView {
        // "+ Add" lists only the add-ons in the profile, added as a device is (P22). The lines keep their names from
        // the full list (`lens.commands`).
        addon_commands: {
            let used = p.addons();
            std::sync::Arc::new(
                (addon_commands.iter())
                    .filter(|a| used.contains(&a.device))
                    .cloned()
                    .collect(),
            )
        },
        asked: look,
        mode,
        device,
        input,
        modes: tree(p),
        game_states: (p.game_states.iter().zip(p.game_state_ids()))
            .map(|(g, id)| sidestick_gui::model::ConfigLine {
                mode: mode_ref(p, id),
                changes: p.mode_changes(id),
                entries: g.used_for.clone(),
            })
            .collect(),
        // Filled by the controller for the mode its delete question is open on.
        delete: None,
        devices,
        games: game_lines,
        inputs,
        stack,
        // Filled by home, which has the presets and every profile (`Home::device_view`).
        presets: Vec::new(),
        led_presets: Vec::new(),
        pictures: Default::default(),
        macro_presets: Vec::new(),
        saturation_presets: Vec::new(),
        moves: (device.zip(input)).map_or_else(Vec::new, |(device, control)| {
            lens.moved(&lens.moves(InputRef { device, control }))
        }),
        trims: lens.trims(),
        signals: Vec::new(),
        merges: p
            .merges
            .iter()
            .enumerate()
            .map(|(i, m)| MergeLine {
                name: m.name.clone(),
                how: m.how,
                from: m.from,
                // What Delete merge would break, for its question (C13).
                breaks: {
                    let mut without = p.clone();
                    match without.unmerge(i) {
                        Ok(()) => sidestick_core::go::newly_broken(p, &without),
                        Err(_) => Vec::new(),
                    }
                },
                rest: p.merge_rest(i),
                readings: m.from.map(|f| p.reading(f)),
            })
            .collect(),
        stepped: (0..p.stepped.len())
            .map(|i| stepped_line(&lens, i))
            .collect(),
        axes: axes(p, bindings),
        reading,
        range_followed: (device.zip(input))
            .and_then(|(device, control)| p.range_followed(InputRef { device, control })),
        rest_calibrated: (device.zip(input))
            .is_some_and(|(device, control)| p.rest_at(InputRef { device, control }).is_some()),
        splits,
        driven: p
            .stacks
            .iter()
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Axis { target, .. } => target.vjoy(),
                _ => None,
            })
            .collect(),
        // The game axes it drives, "+ Add"'s add-on menu dims them (K10).
        screens: lens.screens(&members),
        brightness: crate::brightness::offered(bindings),
        game_driven: p
            .stacks
            .iter()
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Axis {
                    target: AxisTarget::Game(g),
                    ..
                } => Some(p.one_axis(g)),
                _ => None,
            })
            .collect(),
        vjoy_buttons: p.used_vjoy_buttons(),
        vjoy_for,
        zones: (0..p.zones.len()).map(|z| zone_ref(p, z)).collect(),
        leds: led_canvases(p, bindings, &lens.order),
        // Home fills it (its profiles and `bindings.toml`).
        typed: None,
        wait_addons: Vec::new(),
    };
    // What a wait row can be linked to (IDEAS.md "The waits on the game"): once per view, not per frame.
    view.wait_addons = sidestick_gui::wait_link::addons(&view.devices, &view.games, &view.zones);
    view
}

/// The LED canvases (N steps 2 and 3): the devices whose LEDs we can set (Virpil's, by their USB vendor ID: no USB
/// scan here), every address each may have, with what each shows through the modes `order` (the view's mode lens)
/// and in the device's own colors.
fn led_canvases(
    p: &Profile,
    bindings: &Bindings,
    order: &[ModeId],
) -> Vec<sidestick_gui::model::LedCanvas> {
    use sidestick_core::led::{DeviceLed, LedState};
    use sidestick_gui::model::{LedCanvas, LedGroupLine, LedPaint, LedSpot, PaintFrom};
    let here = order.first().copied().unwrap_or(ModeId::DEFAULT);
    let uses = led_uses(p, order);
    let members = p.members();
    bindings
        .devices
        .iter()
        .enumerate()
        // Every bound device with LEDs, in the profile or not: its layout and groups are the device's. Not one set as
        // "Not used": left alone, never read nor lit, so no canvas nor LED picker offers it.
        .filter(|(_, b)| !b.not_used)
        .filter_map(|(_, b)| {
            let f = &b.fingerprint;
            sidestick_output::brand::addresses(f.vid, f.pid).map(|all| (b, all))
        })
        .map(|(b, all)| {
            let own = p.owns_groups(b.id);
            let lens = p.led_lens(b.id, order);
            let profile_group = |id| p.led_group(b.id, id).map(|g| g.name.clone());
            let device_group = |id| {
                (b.led_groups.iter())
                    .find(|g| g.id == id)
                    .map(|g| g.name.clone())
            };
            let line = |g: &sidestick_core::profile::LedGroup, base| LedGroupLine {
                id: g.id,
                name: g.name.clone(),
                // The profile's; a device group's over every profile: home fills it in.
                uses: p.group_uses(b.id, g.id),
                here: (p.mode_leds.iter())
                    .find(|m| {
                        m.mode == here
                            && m.target
                                == LedTarget::Group {
                                    device: b.id,
                                    id: g.id,
                                }
                    })
                    .map(|m| m.show.clone()),
                base,
                presets: Vec::new(),
                signals: Vec::new(),
            };
            LedCanvas {
                device: b.id,
                label: b.label.clone(),
                color: crate::bindings::color(bindings, b.id),
                spots: all
                    .into_iter()
                    .map(|led| {
                        let at = DeviceLed { device: b.id, led };
                        let group = b.led_groups.iter().find(|g| g.leds.contains(&led));
                        // The device's own colors: its own color, else its group's (G7).
                        let base = match (b.leds.get(&led), group) {
                            (Some(&c), _) => Some((c, None)),
                            (None, Some(g)) => b.group_colors.get(&g.id).map(|&c| (c, Some(g.id))),
                            (None, None) => None,
                        };
                        let base_paint = |from| {
                            base.map(|(c, g)| LedPaint {
                                show: LedState::Solid(c),
                                from,
                                group: g.and_then(device_group),
                            })
                        };
                        let mode = match lens.get(&led) {
                            Some((show, m, via)) => Some(LedPaint {
                                show: show.clone(),
                                from: if *m == here {
                                    PaintFrom::Here
                                } else {
                                    PaintFrom::Mode(mode_ref(p, *m))
                                },
                                group: via.and_then(profile_group),
                            }),
                            None => base_paint(PaintFrom::AllProfiles),
                        };
                        LedSpot {
                            led,
                            name: b.led_name(led).map(str::to_string),
                            at: b.led_at(led),
                            group: group.map(|g| g.id),
                            copy_group: if own {
                                p.group_of(at).map(|g| g.id)
                            } else {
                                None
                            },
                            mode,
                            base: base_paint(PaintFrom::Here),
                            used_by: uses.get(&at).copied(),
                        }
                    })
                    .collect(),
                groups: b
                    .led_groups
                    .iter()
                    .map(|g| line(g, b.group_colors.get(&g.id).copied()))
                    .collect(),
                copy: own.then(|| {
                    (p.led_groups.iter())
                        .filter(|g| g.device == b.id)
                        .map(|g| line(g, None))
                        .collect()
                }),
                copy_only: if own {
                    p.copy_only_groups(b.id, &b.led_groups)
                } else {
                    Vec::new()
                },
                no_leds: b.no_leds,
                setup_done: b.led_setup_done(),
                fixed: sidestick_output::brand::fixed_layout(b.fingerprint.vid, b.fingerprint.pid)
                    .is_some(),
                member: members.contains(&b.id),
            }
        })
        .collect()
}

/// The LEDs a live button uses through the modes `order` (point 6): per input, the stacks of the first mode that has
/// one, their LED actions (enabled), an LED or a group's LEDs. The first input found keeps the LED; one with an
/// `off` color (it always shows its LED) beats one shown only while held.
fn led_uses(
    p: &Profile,
    order: &[ModeId],
) -> HashMap<sidestick_core::led::DeviceLed, sidestick_gui::model::LedUse> {
    use sidestick_gui::model::LedUse;
    let mut out: HashMap<sidestick_core::led::DeviceLed, LedUse> = HashMap::new();
    let inputs: BTreeSet<InputRef> = p.stacks.iter().map(|s| s.input).collect();
    for input in inputs {
        let Some(&mode) = order
            .iter()
            .find(|&&m| p.stacks.iter().any(|s| s.input == input && s.mode == m))
        else {
            continue;
        };
        for s in (p.stacks.iter()).filter(|s| s.input == input && s.mode == mode) {
            for a in s.actions.iter().filter(|a| a.enabled) {
                let (off, stays) = match &a.kind {
                    // "On each press" or a toggle: it stays after a release, not "while held".
                    ActionKind::Led {
                        off,
                        on_press,
                        setup,
                        ..
                    } => (off, *on_press || setup.toggle),
                    // A screen's light is there pressed or not.
                    kind => match kind.screen() {
                        Some(s) => (&s.light.off, true),
                        None => continue,
                    },
                };
                let own = p.this_key(input, &a.kind);
                // An LED its `off` lines name shows something released too.
                let offs: BTreeSet<_> = p
                    .list_leds(
                        off.iter()
                            .flat_map(sidestick_core::profile::LedLine::targets)
                            .map(|t| t.on_key(own)),
                    )
                    .collect();
                for led in p.list_leds(a.kind.led_targets().map(|t| t.on_key(own))) {
                    let found = LedUse {
                        control: input.control,
                        held_only: !stays && !offs.contains(&led),
                    };
                    let e = out.entry(led).or_insert(found);
                    if e.held_only && !found.held_only {
                        *e = found;
                    }
                }
            }
        }
    }
    out
}

/// Zone `z` as a condition sees it, from the first stack defining it.
fn zone_ref(p: &Profile, z: usize) -> sidestick_gui::model::ZoneRef {
    let defined = p.stacks.iter().find_map(|s| {
        s.actions.iter().find_map(|a| match &a.kind {
            ActionKind::Zone(zone) if zone.zone == z => Some((s.input, zone, a.enabled)),
            _ => None,
        })
    });
    sidestick_gui::model::ZoneRef {
        id: p.zones[z].id,
        name: p.zones[z].name.clone(),
        axis: defined.map(|(axis, _, _)| axis),
        range: defined.map_or((0.0, 0.0), |(_, zone, _)| {
            sidestick_core::travel::raw_range(zone.low, zone.high)
        }),
        enabled: defined.is_some_and(|(_, _, on)| on),
    }
}

/// An axis moved by steps, as its dialog shows it.
fn stepped_line(lens: &Lens, i: usize) -> SteppedLine {
    let p = lens.p;
    let a = &p.stepped[i];
    let mut without = p.clone();
    let breaks = match without.delete_stepped(i) {
        Ok(()) => sidestick_core::go::newly_broken(p, &without),
        Err(_) => Vec::new(),
    };
    SteppedLine {
        spec: SteppedSpec {
            name: a.name.clone(),
            up: a.up,
            down: a.down,
            reset: a.reset,
            clicks: a.clicks,
        },
        breaks,
        moves: lens.moved(&p.moved_by(stepped_input(i))),
        merge: (p.merged_into(stepped_input(i))).map(|m| p.merges[m].name.clone()),
        set_by: set_by(p, &[stepped_input(i)]),
    }
}

/// How many buttons set one of these axes, as an action or a cycle's row.
fn set_by(p: &Profile, axes: &[InputRef]) -> usize {
    let sets = |s: &&Stack| {
        (s.actions.iter().flat_map(|a| a.kind.axes_set()))
            .any(|set| set.axis.is_some_and(|a| axes.contains(&a)))
    };
    let from: std::collections::BTreeSet<InputRef> =
        p.stacks.iter().filter(sets).map(|s| s.input).collect();
    from.len()
}

/// The axes made from a removed device's buttons, and what goes or stays when it's added without them. None: it has none.
pub fn own_axes(
    p: &Profile,
    bindings: &Bindings,
    device: DeviceId,
) -> Option<sidestick_gui::model::OwnAxes> {
    use sidestick_core::park::{own_axes, start_afresh};
    let own: Vec<InputRef> = (own_axes(p, device).into_iter())
        .map(stepped_input)
        .collect();
    if own.is_empty() {
        return None;
    }
    let lens = Lens::new(p, bindings, ModeId::DEFAULT);
    let mut merges: Vec<usize> = own.iter().filter_map(|i| p.merged_into(*i)).collect();
    // Two of them may be in one merge, with another's between.
    merges.sort_unstable();
    merges.dedup();
    // What's on another of them, or on a merge that goes, goes with it.
    let goes =
        |input: InputRef| own.contains(&input) || merges.iter().any(|m| merge_input(*m) == input);
    let places: Vec<(usize, usize)> = (own.iter().flat_map(|i| p.moved_by(*i)))
        .filter(|(s, _)| !goes(p.stacks[*s].input))
        .collect();
    Some(sidestick_gui::model::OwnAxes {
        names: (own.iter().filter_map(|i| stepped_of(*i)))
            .map(|i| p.stepped[i].name.clone())
            .collect(),
        moves: lens.moved(&places),
        set_by: set_by(p, &own),
        merges: merges.iter().map(|m| p.merges[*m].name.clone()).collect(),
        breaks: sidestick_core::go::newly_broken(p, &start_afresh(p, device)),
    })
}

/// Every axis of the profile's devices, in the bindings' order, then the ones moved by steps (the merge dialog's choices).
fn axes(p: &Profile, bindings: &Bindings) -> Vec<AxisChoice> {
    let members = p.members();
    let has_actions =
        |input: InputRef| (p.stacks.iter()).any(|s| s.input == input && !s.actions.is_empty());
    let mut out = Vec::new();
    for b in &bindings.devices {
        if !members.contains(&b.id) {
            continue;
        }
        for a in &b.fingerprint.axes {
            let input = InputRef {
                device: b.id,
                control: Control::Axis(*a),
            };
            out.push(AxisChoice {
                input,
                device: b.label.clone(),
                color: crate::bindings::color(bindings, b.id),
                has_actions: has_actions(input),
            });
        }
    }
    out.extend((0..p.stepped.len()).map(|i| {
        let input = stepped_input(i);
        AxisChoice {
            input,
            // Its name says it all ([`DeviceView::made_name`]).
            device: String::new(),
            color: crate::bindings::color(bindings, p.stepped[i].up.device),
            has_actions: has_actions(input),
        }
    }));
    out
}

/// The mode tree, depth first, children in the profile's order.
fn tree(p: &Profile) -> Vec<ModeLine> {
    fn walk(p: &Profile, mode: ModeId, depth: usize, out: &mut Vec<ModeLine>) {
        if out.iter().any(|l| l.mode.id == mode) || depth > p.modes.len() {
            return; // a loop: refused when loading
        }
        out.push(ModeLine {
            mode: mode_ref(p, mode),
            depth,
            start: p.start_mode == mode,
            parent: p.mode_parent(mode).map(|parent| mode_ref(p, parent)),
            changes: p.mode_changes(mode),
            switched_by: p.mode_switched_by(mode),
        });
        for i in 0..p.modes.len() {
            let child = ModeId(i + 1);
            if p.mode_parent(child) == Some(mode) {
                walk(p, child, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(p, ModeId::DEFAULT, 0, &mut out);
    out
}

fn mode_ref(p: &Profile, id: ModeId) -> ModeRef {
    ModeRef {
        id,
        key: p.mode_id(id),
        name: p.mode_name(id).to_string(),
        color: p.mode_color(id),
    }
}

/// A device's inputs: its own (from the binding's fingerprint), then any the profile names that it lacks.
/// The inputs the device has, as last read (its binding's fingerprint); None: not bound.
fn own_controls(bindings: &Bindings, device: DeviceId) -> Option<BTreeSet<Control>> {
    let b = bindings.devices.iter().find(|b| b.id == device)?;
    Some(b.fingerprint.controls())
}

/// An add-on's: its values then its states' values, as numbered (its list's order first), then any other its stacks
/// read. A state its list marks `game_states_only` (what a game state is used for: MSFS's category, engine type and
/// count) is left out unless a stack reads it.
fn controls(
    p: &Profile,
    bindings: &Bindings,
    device: DeviceId,
    games: &[GameInputs],
    addons: &[AddonSeed],
) -> Vec<Control> {
    if let Some(g) = games.iter().find(|g| g.device == device) {
        let only = addons
            .iter()
            .find(|a| a.seed.device == device)
            .map(|a| &a.states_only);
        let mut list: Vec<Control> = (g.inputs())
            .filter(|(_, name)| match name {
                GameInput::State { state, .. } => !only.is_some_and(|o| o.contains(*state)),
                _ => true,
            })
            .map(|(i, _)| i.control)
            .collect();
        for s in p.stacks.iter().filter(|s| s.input.device == device) {
            if !list.contains(&s.input.control) {
                list.push(s.input.control);
            }
        }
        return list;
    }
    let mut all = own_controls(bindings, device).unwrap_or_default();
    all.extend(
        p.stacks
            .iter()
            .filter(|s| s.input.device == device)
            .map(|s| s.input.control),
    );
    all.into_iter().collect()
}

/// A unit as shown: the add-on's words when it says `unit` for this number ("kt"), else its key word ("km-per-hour": a
/// unit its list no longer says, or no list here).
fn unit_words(number: Option<&sidestick_core::game::GameNumber>, unit: &str) -> UnitWords {
    match number.filter(|n| n.unit.as_deref() == Some(unit)) {
        Some(n) => {
            let one = n.shown.clone().unwrap_or_else(|| unit.to_string());
            let many = n.shown_many.clone().unwrap_or_else(|| one.clone());
            UnitWords { one, many }
        }
        None => UnitWords {
            one: unit.to_string(),
            many: unit.to_string(),
        },
    }
}

/// Every game input's name, checked against its add-on's list (`addon.toml`; C13): there, missing (read as off), or
/// not checked (no add-on for it here).
fn game_lines(games: &[GameInputs], addons: &[AddonSeed]) -> Vec<GameLine> {
    let mut lines = Vec::new();
    for g in games {
        let first = lines.len();
        let addon = addons.iter().find(|a| a.seed.device == g.device);
        let seed = addon.map(|a| &a.seed);
        for (input, name) in g.inputs() {
            let check = match seed {
                None => NameCheck::NotChecked,
                Some(s) if s.input_of(&name).is_some() => NameCheck::There,
                Some(_) => NameCheck::Missing,
            };
            let key = match name {
                GameInput::Value(k) | GameInput::Number(k) | GameInput::State { state: k, .. } => k,
            };
            let label = addon.and_then(|a| a.names.get(key)).cloned();
            let plain = addon.is_some_and(|a| a.plain.contains(key));
            let yours = g.typed.iter().any(|t| t.def.name == key);
            let name = match name {
                GameInput::Value(v) => GameName::Value(v.to_string()),
                GameInput::Number(n) => GameName::Number(n.to_string()),
                GameInput::State { state, is } => GameName::State {
                    state: state.to_string(),
                    is: is.to_string(),
                },
            };
            // A number's unit as its list says it: its live value's words, and what a new zone is typed in (Z15).
            let unit = (g.number_of(input.control))
                .and_then(|n| n.unit.as_deref().map(|u| unit_words(Some(n), u)));
            lines.push(GameLine {
                input,
                name,
                check,
                label,
                plain,
                yours,
                unit,
            });
        }
        // A name of the user's with words: its values in the form's order (a cycle following it deals them in that
        // order), not their numbers' (a word added in the middle is numbered last); a word gone after them.
        for t in &g.typed {
            let sidestick_core::game::typed::TypedKind::Values(values) = &t.def.kind else {
                continue;
            };
            let at: Vec<usize> = (first..lines.len())
                .filter(|&i| matches!(&lines[i].name, GameName::State { state, .. } if *state == t.def.name))
                .collect();
            let mut own: Vec<GameLine> = at.iter().map(|&i| lines[i].clone()).collect();
            own.sort_by_key(|l| match &l.name {
                GameName::State { is, .. } => values
                    .iter()
                    .position(|v| v.is == *is)
                    .unwrap_or(usize::MAX),
                _ => usize::MAX,
            });
            for (i, l) in at.into_iter().zip(own) {
                lines[i] = l;
            }
        }
    }
    lines
}

/// The profile looked at through one mode.
struct Lens<'a> {
    p: &'a Profile,
    bindings: &'a Bindings,
    order: Vec<ModeId>,
    /// The axis actions another input always beats in this mode (C10: the yellow "driven by …").
    never: Vec<sidestick_core::drives::NeverDrives>,
    /// Per output, who drives it in this mode (for the footnote).
    drivers: HashMap<Target, Vec<InputRef>>,
    /// The linked actions left alone in their stack (A7), (stack, action).
    alone: Vec<(usize, usize)>,
    /// The add-ons that take commands: a game command's line names its add-on and its command (output to the game).
    commands: &'a [sidestick_gui::model::AddonCommands],
    /// The add-ons here, for their names.
    addons: &'a [AddonSeed],
}

/// What an input shows ([`Lens::shown`]).
struct Shown {
    /// The input its stacks are on.
    input: InputRef,
    merge: Option<MergeTag>,
    stepped: Option<SteppedTag>,
}

impl<'a> Lens<'a> {
    fn new(p: &'a Profile, bindings: &'a Bindings, mode: ModeId) -> Self {
        let mut lens = Self {
            p,
            bindings,
            order: p.lens(mode),
            drivers: HashMap::new(),
            never: Vec::new(),
            alone: p.alone_linked(),
            commands: &[],
            addons: &[],
        };
        let inputs: BTreeSet<InputRef> = p.stacks.iter().map(|s| s.input).collect();
        let mut drivers: HashMap<Target, Vec<InputRef>> = HashMap::new();
        // The stacks in charge here, less the ones a merge overrides (an axis's own while merged, the merge's
        // while unmerged): the one rule the engine skips by ([`Profile::overridden`]), as `never_drives`.
        let overridden = p.overridden(mode);
        for input in inputs {
            let at = p.inherited_from(input, mode).map(|(_, at)| at);
            for s in at.into_iter().flatten().filter(|s| !overridden.contains(s)) {
                let stack = &p.stacks[s];
                for a in stack.actions.iter().filter(|a| a.enabled) {
                    if let Some(t) = lens.target(&a.kind, input)
                        // A command is never "already driven": the gear on two buttons is normal. A screen
                        // says so itself, screen by screen.
                        && !matches!(t, Target::Game { .. } | Target::Screen)
                    {
                        let list = drivers.entry(t).or_default();
                        if !list.contains(&input) {
                            list.push(input);
                        }
                    }
                }
            }
        }
        lens.drivers = drivers;
        lens.never = p.never_drives(mode);
        lens
    }

    fn mode_ref(&self, id: ModeId) -> ModeRef {
        mode_ref(self.p, id)
    }

    /// The input whose stacks `input` shows: a button moving an axis by steps shows that axis's (DESIGN.md "Encoder to
    /// axis"), a merged source its merge's ("Merges in the GUI and in modes"), unless it's off in this mode (T9: its stack here
    /// empty, a source with its own).
    fn shown(&self, input: InputRef) -> Shown {
        let stepped = self.p.stepped_by(input).map(|i| {
            let a = &self.p.stepped[i];
            SteppedTag {
                index: i,
                name: a.name.clone(),
                role: match input {
                    b if b == a.up => SteppedRole::Up,
                    b if b == a.down => SteppedRole::Down,
                    _ => SteppedRole::Reset,
                },
                here: self.p.stepped_on(i, &self.order),
                kept: self.p.stacks.iter().any(|s| s.input == input),
            }
        });
        let input = match &stepped {
            Some(t) if t.here => stepped_input(t.index),
            _ => input,
        };
        let Some(m) = self.p.merged_into(input) else {
            return Shown {
                input,
                merge: None,
                stepped,
            };
        };
        let merged = merge_input(m);
        // As the engine decides: the merge's switch in this mode ([`Profile::merge_state`]).
        let unmerged =
            self.p.merge_state(m, &self.order) == sidestick_core::merge_edit::MergeState::Unmerged;
        let tag = MergeTag {
            index: m,
            name: self.p.merges[m].name.clone(),
            here: !unmerged,
            kept: self.p.stacks.iter().any(|s| s.input == input),
        };
        Shown {
            input: if unmerged { input } else { merged },
            merge: Some(tag),
            stepped,
        }
    }

    /// The input's stacks in charge, and the mode they come from (None: no stack anywhere up the tree).
    fn stacks(&self, input: InputRef) -> (Option<ModeId>, Vec<&'a Stack>) {
        for &m in &self.order {
            let found: Vec<&Stack> = self
                .p
                .stacks
                .iter()
                .filter(|s| s.input == input && s.mode == m)
                .collect();
            if !found.is_empty() {
                return (Some(m), found);
            }
        }
        (None, Vec::new())
    }

    /// A device's name and color; an add-on's: the user's name for it, else its game's short one ("MSFS"), never its hidden ID.
    fn label(&self, device: DeviceId) -> (String, sidestick_core::led::Color) {
        let color = crate::bindings::color(self.bindings, device);
        if let Some(g) = self.p.games.iter().find(|g| g.device == device) {
            let addon = self.addons.iter().find(|a| a.seed.device == device);
            let own = self.bindings.addon_labels.get(&g.signature).cloned();
            let name = own.or_else(|| Some(addon?.short.clone()));
            let color = self.bindings.addons.get(&g.signature).copied();
            return (
                name.unwrap_or_else(|| g.signature.clone()),
                color.unwrap_or_else(|| crate::bindings::color(self.bindings, device)),
            );
        }
        (self.bindings.devices.iter())
            .find(|b| b.id == device)
            .map_or_else(|| (device.to_string(), color), |b| (b.label.clone(), color))
    }

    fn axis_target(&self, target: &AxisTarget) -> Target {
        match target {
            AxisTarget::VJoy(target) => Target::VJoyAxis(*target),
            // A game axis (output to the game, its axes): its add-on's name and the axis's; not on this PC, its signature and
            // key (never blank). "Already driven" as any axis (K10).
            AxisTarget::Game(g) => {
                let addon = self.commands.iter().find(|a| a.signature == g.game);
                Target::GameAxis {
                    addon: addon.map_or_else(|| g.game.clone(), |a| a.name.clone()),
                    axis: addon
                        .map_or(g.name.as_str(), |a| a.axis_label(&g.name))
                        .to_string(),
                }
            }
        }
    }

    /// The screens of the profile's devices (`members`), and the Screen actions in charge in this mode, those turned off left
    /// out: they show nothing.
    fn screens(&self, members: &BTreeSet<DeviceId>) -> sidestick_gui::model::Screens {
        use sidestick_gui::model::{LitBy, ScreenDevice, ScreenLine, ScreenValue, Screens};
        let devices: Vec<_> = (self.bindings.devices.iter())
            .filter(|b| members.contains(&b.id))
            .map(|b| ScreenDevice {
                id: b.id,
                label: b.label.clone(),
                screens: sidestick_core::brand::screens(b.fingerprint.vid, b.fingerprint.pid)
                    .collect(),
            })
            .filter(|d| !d.screens.is_empty())
            .collect();
        let overridden = (self.order.first()).map(|m| self.p.overridden(*m));
        let in_charge = |s: usize| {
            let stack = &self.p.stacks[s];
            self.stacks(stack.input).0 == Some(stack.mode)
                && overridden.as_ref().is_none_or(|o| !o.contains(&s))
        };
        let mut lines = Vec::new();
        let shown: Vec<_> = (self.p.screens())
            .filter(|&(s, a, _)| self.p.stacks[s].actions[a].enabled && in_charge(s))
            .collect();
        let one_with = |this: (usize, usize)| -> Vec<(usize, usize)> {
            (shown.iter().map(|&(s, a, _)| (s, a)))
                .filter(|o| *o != this && self.p.one_screen(this, *o))
                .collect()
        };
        for &(s, index, screen) in &shown {
            let stack = &self.p.stacks[s];
            let Some(at) = self.p.stack_at(s) else {
                continue;
            };
            lines.push(ScreenLine {
                screen: screen.clone(),
                input: stack.input,
                from: self.driver(stack.input),
                at,
                index,
                one_with: (one_with((s, index)).into_iter())
                    .filter_map(|(s, a)| Some((self.p.stack_at(s)?, a)))
                    .collect(),
                of: match Modifier::of(&stack.actions[index]) {
                    Some(m) => ScreenValue::Amount(m.kind),
                    None => screen_value(self.p, stack),
                },
                place: self.shown_on(stack.input),
                mode: self.p.mode_id(stack.mode),
            });
        }
        let keys: Vec<_> = (devices.iter())
            .flat_map(|d| {
                (d.screens.iter()).map(|&screen| DeviceScreen {
                    device: d.id,
                    screen,
                })
            })
            .filter_map(|on| Some((on, on.light()?)))
            .collect();
        let mut lit = Vec::new();
        for s in (0..self.p.stacks.len()).filter(|&s| !keys.is_empty() && in_charge(s)) {
            self.lit_by(s, &keys, &mut lit);
        }
        // Axes that are one on a key light it once.
        lit.retain(|l: &sidestick_gui::model::KeyLit| {
            let place = l.index.map(|i| (l.at, i));
            let mut before = lines.iter().take_while(|o| Some((o.at, o.index)) != place);
            l.by != LitBy::Screen || !before.any(|o| place.is_some_and(|p| o.one_with.contains(&p)))
        });
        let (stacks, zones, steps) = match keys.is_empty() {
            true => Default::default(),
            false => (self.led_stacks(), self.zones_here(&in_charge), self.steps()),
        };
        Screens {
            devices,
            lines,
            lit,
            stacks,
            zones,
            steps,
        }
    }

    /// The stacks in charge on what's on or off, each input's with its LED action.
    fn led_stacks(&self) -> Vec<sidestick_gui::model::InputStack> {
        let inputs: BTreeSet<InputRef> = (self.p.stacks.iter().map(|s| s.input))
            .filter(|i| zone_of(*i).is_some() || !i.control.reads_as_axis())
            .collect();
        (inputs.into_iter())
            .filter_map(|input| {
                let (mode, stacks) = self.stacks(input);
                let led = |s: &Stack| {
                    (s.actions.iter()).position(|a| matches!(a.kind, ActionKind::Led { .. }))
                };
                let block = stacks.iter().position(|s| led(s).is_some()).unwrap_or(0);
                let (mode, stack) = (mode?, *stacks.get(block)?);
                Some(sidestick_gui::model::InputStack {
                    at: StackAt { mode, input, block },
                    mode: self.mode_ref(mode),
                    led: led(stack).map(|i| (i, stack.actions[i].clone())),
                    alone: stack.actions.len() == 1,
                })
            })
            .collect()
    }

    fn zones_here(&self, in_charge: &impl Fn(usize) -> bool) -> Vec<(InputRef, Driver)> {
        let mut zones = Vec::new();
        for s in (0..self.p.stacks.len()).filter(|&s| in_charge(s)) {
            let stack = &self.p.stacks[s];
            for a in &stack.actions {
                if let ActionKind::Zone(z) = &a.kind
                    && !zones.iter().any(|(i, _)| *i == zone_input(z.zone))
                {
                    zones.push((zone_input(z.zone), self.driver(stack.input)));
                }
            }
        }
        zones
    }

    fn steps(&self) -> Vec<InputRef> {
        (self.p.stepped.iter().enumerate())
            .filter(|(i, _)| self.p.stepped_on(*i, &self.order))
            .flat_map(|(_, a)| a.buttons())
            .collect()
    }

    /// The device input a stack shows on: a zone's on its axis, a merge's on its first source.
    fn shown_on(&self, input: InputRef) -> InputRef {
        let axis = match zone_of(input) {
            Some(_) => self.p.zone_on(input).unwrap_or(input),
            None => input,
        };
        self.p.sources(axis).first().copied().unwrap_or(axis)
    }

    /// What the stack `s` lights among `keys`: its LED actions, its Screens' lights and its conditions' lights.
    fn lit_by(
        &self,
        s: usize,
        keys: &[(DeviceScreen, sidestick_core::led::DeviceLed)],
        out: &mut Vec<sidestick_gui::model::KeyLit>,
    ) {
        use sidestick_core::led::LedState;
        use sidestick_core::profile::LedLine;
        use sidestick_gui::model::LitBy;
        let stack = &self.p.stacks[s];
        let Some(at) = self.p.stack_at(s) else {
            return;
        };
        let actions = || (stack.actions.iter().enumerate()).filter(|(_, a)| a.enabled);
        let here = self.p.own_light(stack.input);
        let game = self.p.from_game(stack.input);
        let lists = actions()
            .flat_map(|(i, a)| {
                let (lines, off) = a.kind.led_lists();
                let own = self.p.this_key(stack.input, &a.kind);
                let (by, preset) = match &a.kind {
                    ActionKind::Led { preset, .. } => (LitBy::Leds, preset.is_some()),
                    kind => match kind.screen() {
                        Some(s) => (LitBy::Screen, s.light.preset.is_some()),
                        None => (LitBy::Leds, false),
                    },
                };
                let light = &a.when;
                let linked = light.light_preset.is_some();
                [
                    (Some(i), by, preset, own, [off, lines]),
                    (
                        Some(i),
                        LitBy::Condition,
                        linked,
                        here,
                        [&[], light.light.as_slice()],
                    ),
                ]
            })
            .chain([(
                None,
                LitBy::Condition,
                stack.when.light_preset.is_some(),
                here,
                [&[], stack.when.light.as_slice()],
            )]);
        let lists = lists.filter(|(.., l)| l.iter().any(|l| !l.is_empty()));
        for (index, by, preset, own, lists) in lists {
            let parts = keys
                .iter()
                .flat_map(|k| KeyPart::ALL.into_iter().map(move |p| (k, p)));
            for (&(on, key), part) in parts {
                let Some(led) = key.led.part(part).map(|led| DeviceLed { led, ..key }) else {
                    continue;
                };
                let covers = |t: &LedTarget| self.p.target_covers(&t.on_key(own), led);
                // Its last look there, the waits aside: what it lights the key with, not when.
                let look = |l: &[LedLine]| -> Option<LedState> {
                    l.iter().rev().find_map(|l| match l {
                        LedLine::Show { targets, show } if targets.iter().any(covers) => {
                            Some(show.clone())
                        }
                        _ => None,
                    })
                };
                let looks = lists.map(look);
                if looks.iter().all(Option::is_none) {
                    continue;
                }
                let aims = |lines: &[LedLine]| -> Vec<LedTarget> {
                    let all = lines.iter().flat_map(LedLine::targets).copied();
                    all.filter(|t| covers(t)).collect()
                };
                // Ranked as the engine does, by the list that plays strongest: "on" if it lights the part, else "off".
                let held = looks[1].is_some();
                let through_group = aims(lists[usize::from(held)])
                    .iter()
                    .all(LedTarget::is_group);
                let group = lists.into_iter().flat_map(aims).find_map(|t| match t {
                    LedTarget::Group { device, id } => self.p.led_group(device, id),
                    _ => None,
                });
                out.push(sidestick_gui::model::KeyLit {
                    on,
                    part,
                    by,
                    rank: sidestick_core::eval::led_rank(through_group, held, game),
                    looks,
                    group: group.map(|g| g.name.clone()),
                    preset,
                    from: self.driver(stack.input),
                    at,
                    index,
                    place: self.shown_on(stack.input),
                    mode: self.p.mode_id(stack.mode),
                });
            }
        }
    }

    /// The saturations and the trims an input moves, itself or the axis it moves by steps, (stack, action).
    fn moves(&self, input: InputRef) -> Vec<(usize, usize)> {
        let stepped = self.p.stepped_by(input).map(stepped_input);
        let mut found = self.p.moved_by(input);
        found.extend(stepped.into_iter().flat_map(|i| self.p.moved_by(i)));
        found
    }

    /// Which kinds those are.
    fn kinds_moved(&self, input: InputRef) -> Vec<ModifierKind> {
        let found = self.moves(input);
        let kind =
            |&(s, a): &(usize, usize)| Modifier::of(&self.p.stacks[s].actions[a]).map(|m| m.kind);
        (ModifierKind::ALL.into_iter())
            .filter(|k| found.iter().any(|x| kind(x) == Some(*k)))
            .collect()
    }

    /// Every trim something moves, with what it trims.
    fn trims(&self) -> Vec<TrimLine> {
        (self.p.trims().filter(|(.., t)| t.by.is_some()))
            .filter_map(|(s, a, t)| {
                Some(TrimLine {
                    trim: t.clone(),
                    axes: self.p.same_axes(self.p.stacks[s].input),
                    line: self.moved(&[(s, a)]).pop()?,
                })
            })
            .collect()
    }

    /// Those, as the knob's card lists them. A merge by its first device axis: its stack shows there.
    fn moved(&self, places: &[(usize, usize)]) -> Vec<MovedLine> {
        let looked = self.order.first().copied();
        (places.iter())
            .filter_map(|&(s, a)| {
                let stack = &self.p.stacks[s];
                let at = *self.p.sources(stack.input).first()?;
                let Modifier { kind, target, .. } = Modifier::of(&stack.actions[a])?;
                Some(MovedLine {
                    kind,
                    place: UseLine {
                        profile: None,
                        device: self.label(at.device).0,
                        input: UseInput::Control(at.control),
                        mode: (Some(stack.mode) != looked)
                            .then(|| self.p.mode_name(stack.mode).to_string()),
                    },
                    target: self.axis_target(target),
                    mode: self.p.mode_id(stack.mode),
                    at,
                })
            })
            .collect()
    }

    /// What an action on `input` drives. None for one that drives nothing itself: a zone, a saturation, a trim.
    fn target(&self, kind: &ActionKind, input: InputRef) -> Option<Target> {
        Some(match kind {
            ActionKind::Axis { target, .. } => self.axis_target(target),
            ActionKind::Button { target, .. } => Target::VJoyButton(*target),
            ActionKind::Hat { target } => Target::VJoyHat(*target),
            ActionKind::Key { keys, .. } => Target::Key(keys.to_string()),
            ActionKind::Mouse { button, .. } => Target::Mouse(*button),
            // Its name on the canvas, else its address; a group by its name.
            ActionKind::Led { .. } => {
                // Every target it names, once each, in the order of its lines.
                let mut targets: Vec<LedTarget> = Vec::new();
                let own = self.p.this_key(input, kind);
                for t in kind.led_targets().map(|t| t.on_key(own)) {
                    if !targets.contains(&t) {
                        targets.push(t);
                    }
                }
                // The first that has a light: "This key" only when it's all there is (EDGE_CASES G29).
                let target = *(targets.iter().find(|t| !matches!(t, LedTarget::ThisKey(_))))
                    .or(targets.first())?;
                let (led, part) = match target {
                    LedTarget::Led(l) => {
                        // A key's part by its key.
                        let (key, part) = l.led.key_and_part();
                        let name = (self.bindings).led_name(DeviceLed { led: key, ..l });
                        match name {
                            Some(name) => (LedCalled::Name(name.to_string()), part),
                            None => (LedCalled::Unnamed(key), part),
                        }
                    }
                    LedTarget::Group { device, id } => {
                        let name = (self.p.led_group(device, id))
                            .map_or_else(|| target.to_string(), |g| g.name.clone());
                        (LedCalled::Name(name), KeyPart::Background)
                    }
                    // Signals only: never in a profile (refused at load).
                    LedTarget::All => (LedCalled::Name(target.to_string()), KeyPart::Background),
                    // No light of its own here: said in the GUI's words.
                    LedTarget::ThisKey(part) => (LedCalled::ThisKey, part),
                };
                Target::Led {
                    device: (target.device()).map_or_else(String::new, |d| self.label(d).0),
                    more: targets.len() - 1,
                    led,
                    part,
                }
            }
            ActionKind::Macro { preset, steps, .. } => Target::Macro {
                preset: preset.as_ref().map(|l| l.name.clone()),
                steps: sidestick_gui::macro_steps::count(steps.steps()),
            },
            ActionKind::Cycle { .. } => Target::Cycle,
            ActionKind::Screen(_) => Target::Screen,
            ActionKind::Brightness { turn } => Target::Brightness(*turn),
            ActionKind::SetAxis(s) => {
                Target::SetAxis(sidestick_gui::set_axis_form::Said::of(s, |a| {
                    stepped_name(self.p, a)
                }))
            }
            // Its add-on's name and its command's label; not on this PC, its signature and key (never blank).
            ActionKind::Game { command, .. } => {
                let addon = self.commands.iter().find(|a| a.signature == command.game);
                Target::Game {
                    addon: addon.map_or_else(|| command.game.clone(), |a| a.name.clone()),
                    command: addon
                        .map_or(command.name.as_str(), |a| a.label(command))
                        .to_string(),
                }
            }
            _ => return None,
        })
    }

    fn driver(&self, input: InputRef) -> Driver {
        if let Some(z) = zone_of(input) {
            return Driver::Zone(self.zone_name(z));
        }
        if let Some(m) = merge_index(input.device) {
            return Driver::Merge(
                self.p
                    .merges
                    .get(m)
                    .map_or_else(|| m.to_string(), |m| m.name.clone()),
            );
        }
        if let Some(i) = stepped_of(input) {
            let name = self.p.stepped.get(i).map(|a| a.name.clone());
            return Driver::Stepped(name.unwrap_or_else(|| i.to_string()));
        }
        let (device, color) = self.label(input.device);
        Driver::Input {
            device,
            color,
            control: input.control,
        }
    }

    /// The input that always beats this action on its output (C10), named, if any.
    fn driven_by(&self, stack: &Stack, action: usize) -> Option<(Driver, InputRef)> {
        let at = self.p.stacks.iter().position(|s| std::ptr::eq(s, stack))?;
        let n = self
            .never
            .iter()
            .find(|n| n.stack == at && n.action == action)?;
        Some((self.driver(n.by), n.by))
    }

    /// The action's link to its preset's shared condition, or the offer of one (DESIGN.md "A preset's condition, shared
    /// in a profile").
    fn shared_line(&self, stack: &Stack, action: usize) -> Option<SharedLine> {
        let a = &stack.actions[action];
        let (id, linked) = match a.shared {
            Some(id) => (id, true),
            None if a.when.is_empty() => (self.p.shared_of_preset(a.preset.as_ref()?)?.id, false),
            None => return None,
        };
        let at = self.p.stacks.iter().position(|s| std::ptr::eq(s, stack))?;
        Some(SharedLine {
            linked,
            uses: self.p.linked_to(id).len(),
            alone: linked && self.alone.contains(&(at, action)),
        })
    }

    /// How many conditions read zone `z`, anywhere in the profile.
    fn used_by(&self, z: usize) -> usize {
        let input = zone_input(z);
        self.p.conditions().filter(|(_, c)| c.reads(input)).count()
    }

    /// Where the conditions reading zone `z` are, one line each (the zone panel's hover list).
    fn zone_uses(&self, z: usize) -> Vec<UseLine> {
        let input = zone_input(z);
        let edited = self.order.first().copied();
        (self.p.conditions())
            .filter(|(_, c)| c.reads(input))
            .filter_map(|(at, _)| use_line(self.p, self.bindings, at.stack, edited, None))
            .collect()
    }

    /// The modes zone `z` is defined in (its axis's stack and its mode copies), in mode order.
    fn zone_modes(&self, z: usize) -> Vec<String> {
        let mut modes: Vec<ModeId> = self
            .p
            .stacks
            .iter()
            .filter(|s| {
                s.actions
                    .iter()
                    .any(|a| matches!(&a.kind, ActionKind::Zone(d) if d.zone == z))
            })
            .map(|s| s.mode)
            .collect();
        modes.sort();
        modes.dedup();
        modes
            .into_iter()
            .map(|m| self.p.mode_name(m).to_string())
            .collect()
    }

    /// A zone on a game number, as its panel shows it: its range, its margins, its unit's words and Z13's check.
    fn number_zone(
        &self,
        input: InputRef,
        zone: &sidestick_core::profile::Zone,
    ) -> Option<NumberZone> {
        let range = zone.number?;
        let number = (self.p.games.iter())
            .find(|g| g.device == input.device)
            .and_then(|g| g.number_of(input.control));
        let typed = (self.p.zones.get(zone.zone))
            .and_then(|z| z.unit.as_deref())
            .unwrap_or_default();
        // The add-on's list unknown here (unseeded): nothing to check against.
        let check = match number.and_then(|n| n.unit.as_deref()) {
            None => UnitCheck::NotChecked,
            Some(_) => match self.p.wrong_unit(input, zone) {
                Some(now) => UnitCheck::Wrong {
                    unit: now.to_string(),
                    words: unit_words(number, now),
                },
                None => UnitCheck::There,
            },
        };
        Some(NumberZone {
            low: range.low,
            high: range.high,
            margin: range.margin,
            default_margin: number.and_then(|n| n.margin),
            words: unit_words(number, typed),
            whole: number.is_some_and(|n| n.whole),
            check,
        })
    }

    fn zone_name(&self, z: usize) -> String {
        self.p
            .zones
            .get(z)
            .map(|z| z.name.clone())
            .unwrap_or_else(|| z.to_string())
    }

    /// One stack as the stack column shows it: its outputs in groups, its zones, its mode switch.
    fn block(&self, stack: &Stack, input: InputRef, n: usize) -> StackBlock {
        let mut block = StackBlock {
            at: Some(StackAt {
                mode: stack.mode,
                input,
                block: n,
            }),
            when: stack.when.clone(),
            ..StackBlock::default()
        };
        for (index, a) in stack.actions.iter().enumerate() {
            match &a.kind {
                ActionKind::Zone(zone) => {
                    let (from, stacks) = self.stacks(zone_input(zone.zone));
                    // Stored in device space, shown the way the axis reads (Z2).
                    let reading = self.p.reading(input);
                    let (low, high) = shown_range((zone.low, zone.high), reading);
                    block.zones.push(ZoneBlock {
                        action: index,
                        zone: zone.zone,
                        enabled: a.enabled,
                        name: self.zone_name(zone.zone),
                        one_sided: reading.is_some(),
                        reading,
                        used_by: self.used_by(zone.zone),
                        uses: self.zone_uses(zone.zone),
                        modes: self.zone_modes(zone.zone),
                        low,
                        high,
                        when: a.when.clone(),
                        from: from.map(|m| self.mode_ref(m)),
                        blocks: stacks
                            .iter()
                            .enumerate()
                            .map(|(n, s)| self.block(s, zone_input(zone.zone), n))
                            .collect(),
                        number: self.number_zone(input, zone),
                    });
                }
                ActionKind::Switch(switch) => {
                    block.switch = Some(self.switch(a, *switch, index));
                }
                // Its own card, at the bottom above the mode switch (point 16).
                ActionKind::Led { .. } => block.leds.push(ActionLine {
                    index,
                    full: a.clone(),
                    how: how(a, self.p.reading(input), self.p),
                    enabled: a.enabled,
                    warning: None,
                    driven_by: None,
                    shared: None,
                }),
                // Under its output's curves, wherever it sits among them.
                ActionKind::Saturation(s) => {
                    let linked = (self.p.saturations())
                        .filter(|o| o.preset.is_some() && o.preset == s.preset)
                        .count();
                    let line = ActionLine {
                        index,
                        full: a.clone(),
                        how: How::Saturation {
                            max: s.max,
                            by: s.by.map(|by| self.driver(by)),
                            preset: s.preset.as_ref().map(|l| l.name.clone()),
                            linked,
                        },
                        enabled: a.enabled,
                        warning: None,
                        driven_by: None,
                        shared: None,
                    };
                    let target = self.axis_target(&s.target);
                    let g = self.group(&mut block, target, input, Some(&s.target));
                    g.modifiers.push(line);
                }
                ActionKind::Trim(t) => {
                    let line = ActionLine {
                        index,
                        full: a.clone(),
                        how: How::Trim {
                            max: t.max,
                            by: t.by.map(|by| self.driver(by)),
                            invert: t.invert,
                        },
                        enabled: a.enabled,
                        warning: None,
                        driven_by: None,
                        shared: None,
                    };
                    let target = self.axis_target(&t.target);
                    let g = self.group(&mut block, target, input, Some(&t.target));
                    g.modifiers.push(line);
                }
                kind => {
                    let Some(target) = self.target(kind, stack.input) else {
                        continue;
                    };
                    let how = match kind {
                        ActionKind::Screen(s) => How::Screen {
                            device: s.on.map(|on| self.label(on.device).0),
                            own: s.on.is_some_and(|on| on.input() == Some(stack.input)),
                            of: screen_value(self.p, stack),
                        },
                        _ => how(a, self.p.reading(input), self.p),
                    };
                    let line = ActionLine {
                        index,
                        full: a.clone(),
                        how,
                        enabled: a.enabled,
                        warning: None,
                        driven_by: self.driven_by(stack, index),
                        shared: self.shared_line(stack, index),
                    };
                    let axis = match kind {
                        ActionKind::Axis { target, .. } => Some(target),
                        _ => None,
                    };
                    let g = self.group(&mut block, target, input, axis);
                    g.actions.push(line);
                }
            }
        }
        block
    }

    /// The block's group of that output, made when it isn't there yet. `axis`: any axis output, vJoy's or a game's, as the
    /// action names it.
    fn group<'b>(
        &self,
        block: &'b mut StackBlock,
        target: Target,
        input: InputRef,
        axis: Option<&AxisTarget>,
    ) -> &'b mut Group {
        let at = match block.groups.iter().position(|g| g.target == target) {
            Some(at) => at,
            None => {
                let also = (self.drivers.get(&target).into_iter().flatten())
                    .filter(|i| **i != input)
                    .map(|i| (self.driver(*i), *i))
                    .collect();
                let always_wins = axis.is_some_and(|t| {
                    (self.never.iter()).any(|n| n.by == input && n.target == t.one(&self.p.games))
                });
                block.groups.push(Group {
                    target,
                    actions: Vec::new(),
                    modifiers: Vec::new(),
                    also,
                    always_wins,
                });
                block.groups.len() - 1
            }
        };
        &mut block.groups[at]
    }

    fn switch(
        &self,
        a: &sidestick_core::profile::Action,
        switch: Switch,
        action: usize,
    ) -> SwitchLine {
        let (kind, mode) = match switch {
            Switch::Hard(m) => (SwitchKind::Hard, Some(m)),
            Switch::Temporary(m) => (SwitchKind::Temporary, Some(m)),
            Switch::Toggle(m) => (SwitchKind::Toggle, Some(m)),
            Switch::Parent => (SwitchKind::Parent, None),
        };
        SwitchLine {
            action,
            full: a.clone(),
            enabled: a.enabled,
            kind,
            mode: mode.map(|m| self.mode_ref(m)),
            press: a.press,
        }
    }
}

/// Where stack `stack` of `p` is, as the location bar reads it, for a "used by N" hover list (DESIGN.md "Tutorials"):
/// its device and input (a zone's stack: its axis's device and the zone), its mode when it isn't `edited`, the
/// profile's name when it's another (`other`).
pub fn use_line(
    p: &Profile,
    bindings: &Bindings,
    stack: usize,
    edited: Option<ModeId>,
    other: Option<&str>,
) -> Option<UseLine> {
    let s = p.stacks.get(stack)?;
    let label = |d: DeviceId| {
        (bindings.devices.iter())
            .find(|b| b.id == d)
            .map_or_else(|| d.to_string(), |b| b.label.clone())
    };
    let (device, input) = match zone_of(s.input) {
        Some(z) => {
            let axis = p.stacks.iter().find(|a| {
                a.actions
                    .iter()
                    .any(|x| matches!(&x.kind, ActionKind::Zone(zone) if zone.zone == z))
            });
            let name = (p.zones.get(z)).map_or_else(|| z.to_string(), |z| z.name.clone());
            (
                axis.map(|a| label(a.input.device)).unwrap_or_default(),
                UseInput::Zone {
                    axis: axis.map(|a| a.input.control),
                    name,
                },
            )
        }
        None => (label(s.input.device), UseInput::Control(s.input.control)),
    };
    let mode = (Some(s.mode) != edited).then(|| p.mode_name(s.mode).to_string());
    Some(UseLine {
        profile: other.map(str::to_string),
        device,
        input,
        mode,
    })
}

/// A refused edit's message made readable: the profile's check names things by their place in the file ("stack 17,
/// action 1: …"); the device view says where, as its location bar does: "RIGHT VPC Stick WarBRD › Button 4 › vJoy 1
/// button 1: …". Any other message is left as it is.
pub fn locate(problem: &str, p: &Profile, bindings: &Bindings) -> String {
    let Some((stack, action, message)) = numbered(problem) else {
        return problem.to_string();
    };
    match place(stack, action, p, bindings) {
        Some(place) => sidestick_gui::i18n::current().labeled(&place, message),
        None => problem.to_string(),
    }
}

/// A broken profile's problem (EDGE_CASES P24): where it is, by its input when that much reads (`outline`), and by its number, to
/// find it in the file; then what's wrong. A typing mistake: its line.
pub fn broken_problem(
    problem: &str,
    outline: Option<&Profile>,
    bindings: &Bindings,
) -> sidestick_gui::model::BrokenAt {
    use sidestick_gui::model::BrokenAt;
    if let Some((line, why)) = sidestick_core::config::toml_mistake(problem) {
        return BrokenAt {
            input: None,
            line: line.parse().ok(),
            place: None,
            says: why.to_string(),
        };
    }
    match numbered(problem) {
        Some((stack, _, message)) => BrokenAt {
            // Its action isn't named: the outline has none, and what's wrong says what it is.
            input: outline.and_then(|p| place(stack, None, p, bindings)),
            line: None,
            place: problem.split_once(": ").map(|(at, _)| at.to_string()),
            says: message.to_string(),
        },
        None => BrokenAt {
            input: None,
            line: None,
            place: None,
            says: problem.to_string(),
        },
    }
}

/// "stack 17, action 1: …": its numbers, from 1, and what's after them.
fn numbered(problem: &str) -> Option<(usize, Option<usize>, &str)> {
    let (at, message) = problem.strip_prefix("stack ")?.split_once(": ")?;
    let (stack, action) = match at.split_once(", action ") {
        Some((s, a)) => (s, a.parse().ok()),
        None => (at, None),
    };
    Some((stack.parse().ok()?, action, message))
}

/// Where a stack is, and its action when asked, as the location bar says it. None: the profile has no such stack.
fn place(stack: usize, action: Option<usize>, p: &Profile, bindings: &Bindings) -> Option<String> {
    let s = p.stacks.get(stack.checked_sub(1)?)?;
    let w = sidestick_gui::i18n::current();
    let lens = Lens::new(p, bindings, ModeId::DEFAULT);
    let mut parts = Vec::new();
    match zone_of(s.input) {
        Some(z) => {
            // A zone's stack: its axis's device, then the zone.
            let axis = p.stacks.iter().find(|a| {
                a.actions
                    .iter()
                    .any(|x| matches!(&x.kind, ActionKind::Zone(zone) if zone.zone == z))
            });
            if let Some(axis) = axis {
                parts.push(lens.label(axis.input.device).0);
                parts.push(sidestick_gui::describe::input(&w, axis.input.control));
            }
            parts.push(w.get("device.zone", &[("name", &lens.zone_name(z))]));
        }
        None => {
            parts.push(lens.label(s.input.device).0);
            parts.push(sidestick_gui::describe::input(&w, s.input.control));
        }
    }
    if let Some(a) = action
        .and_then(|a| a.checked_sub(1))
        .and_then(|a| s.actions.get(a))
    {
        match (&a.kind, lens.target(&a.kind, s.input)) {
            (ActionKind::Switch(_), _) => parts.push(w.get("device.add_switch", &[])),
            (ActionKind::Zone(z), _) => {
                parts.push(w.get("device.zone", &[("name", &lens.zone_name(z.zone))]));
            }
            (_, Some(t)) => parts.push(sidestick_gui::describe::target(&w, &t)),
            _ => {}
        }
    }
    Some(parts.join(" › "))
}

/// How an action drives its output; a split's part shown the way its axis reads (Z2).
fn how(
    a: &sidestick_core::profile::Action,
    reading: sidestick_core::travel::Reading,
    p: &sidestick_core::profile::Profile,
) -> How {
    match &a.kind {
        ActionKind::Axis { setup, target } => How::Axis {
            rest: p.rest_of(setup, a.part, target),
            curve: match &setup.curve {
                Curve::Linear => CurveKind::Linear,
                Curve::Expo(k) => CurveKind::Expo(*k),
                Curve::Points(s) => CurveKind::Points(s.points().count()),
            },
            preset: a.preset.as_ref().map(|l| l.name.clone()),
            invert: setup.invert,
            part: a.part.map(|p| shown_range(p, reading)),
        },
        ActionKind::Button { setup, .. }
        | ActionKind::Key { setup, .. }
        | ActionKind::Mouse { setup, .. }
        | ActionKind::Led { setup, .. } => How::Button {
            setup: *setup,
            press: a.press,
        },
        ActionKind::Game {
            setup,
            act,
            command,
        } => How::Command {
            act: *act,
            unit: p.value_of(command).map(sidestick_gui::value_form::Unit::of),
            setup: *setup,
            press: a.press,
            held: act.is_hold() || p.mark_of(command).is_held(),
        },
        ActionKind::Macro { repeat, .. } => How::Macro {
            repeat: repeat.is_some(),
        },
        ActionKind::Brightness { .. } => How::Brightness { press: a.press },
        ActionKind::SetAxis(_) => How::SetAxis { press: a.press },
        ActionKind::Cycle { rows } => How::Cycle {
            rows: sidestick_gui::cycle_rows::words(rows, |c| p.value_of(c), |a| stepped_name(p, a)),
            sets: rows.iter().map(|r| r.sets).collect(),
        },
        _ => How::Hat,
    }
}

/// An axis moved by steps, by its name.
fn stepped_name(p: &Profile, axis: InputRef) -> Option<String> {
    Some(p.stepped.get(stepped_of(axis)?)?.name.clone())
}

/// What a Screen's value is in a stack.
fn screen_value(p: &Profile, stack: &Stack) -> sidestick_gui::model::ScreenValue {
    use sidestick_gui::model::ScreenValue;
    let drives = |a: &sidestick_core::profile::Action| {
        a.enabled && matches!(a.kind, ActionKind::Axis { .. })
    };
    match stack.input.control {
        Control::Value(_) | Control::Number(_) => ScreenValue::Game,
        _ if zone_of(stack.input).is_some() || stack.input.device.is_game() => ScreenValue::State,
        _ if stack.actions.iter().any(drives) || !p.trimmed_by(stack.input).is_empty() => {
            ScreenValue::Output
        }
        _ => ScreenValue::Axis,
    }
}

/// The one-line summary: the first output, then what else, counted by kind (each output once).
fn summary(lens: &Lens, stacks: &[&Stack]) -> Summary {
    let mut s = Summary::default();
    let mut counts: Vec<(Piece, usize)> = Vec::new();
    let mut add = |piece: Piece| match counts.iter_mut().find(|(p, _)| *p == piece) {
        Some((_, n)) => *n += 1,
        None => counts.push((piece, 1)),
    };
    let mut seen: Vec<Target> = Vec::new();
    // The axis actions on the main output: (how many, how many shape it with a curve or a preset).
    let (mut on_main, mut shaped) = (0, 0);
    for stack in stacks {
        for (index, a) in stack.actions.iter().enumerate() {
            match &a.kind {
                ActionKind::Zone(_) => add(Piece::Zones),
                ActionKind::Saturation(_) => add(Piece::Saturations),
                ActionKind::Trim(_) => add(Piece::Trims),
                ActionKind::Switch(sw) => s.switch = Some(lens.switch(a, *sw, index)),
                kind => {
                    let Some(t) = lens.target(kind, stack.input) else {
                        continue;
                    };
                    if let ActionKind::Axis { setup, .. } = kind
                        && s.main.as_ref().is_none_or(|m| *m == t)
                    {
                        on_main += 1;
                        if a.preset.is_some() || setup.curve != Curve::Linear {
                            shaped += 1;
                        }
                    }
                    if s.main.is_none() {
                        s.main = Some(t.clone());
                        seen.push(t);
                        continue;
                    }
                    // Each cycle counts: two on one input are two.
                    if seen.contains(&t) && t != Target::Cycle {
                        continue;
                    }
                    add(match &t {
                        Target::VJoyAxis(_) => Piece::Axes,
                        Target::VJoyButton(_) => Piece::Buttons,
                        Target::VJoyHat(_) => Piece::Hats,
                        Target::Key(_) => Piece::Keys,
                        Target::Mouse(_) => Piece::Mouse,
                        Target::Led { .. } => Piece::Leds,
                        Target::Macro { .. } => Piece::Macros,
                        Target::Cycle => Piece::Cycles,
                        Target::Screen => Piece::Screens,
                        Target::Brightness(_) => Piece::Brightness,
                        Target::SetAxis(_) => Piece::AxesSet,
                        Target::Game { .. } => Piece::Commands,
                        Target::GameAxis { .. } => Piece::GameAxes,
                    });
                    seen.push(t);
                }
            }
        }
    }
    // "+ curve" for one shaped axis action, "+ 2 curves" for two on the same output (conditions pick one).
    let curves = if on_main > 1 { on_main } else { shaped };
    if curves > 0 {
        counts.insert(0, (Piece::Curves, curves));
    }
    s.more = counts;
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`super::build`] with no add-on in the folder.
    fn build(
        profile: Option<&Profile>,
        bindings: &Bindings,
        look: Look,
        order: &[sidestick_core::profile::ItemId],
    ) -> DeviceView {
        let (none, here) = (Default::default(), Default::default());
        super::build(profile, bindings, look, order, &[], &none, &here)
    }
    /// "Split" and a cycle's first row start on the vJoy devices that are here, not on one left alone.
    #[test]
    fn a_new_outputs_place_knows_this_pcs_vjoys() {
        // Every output taken off: the stick drives no vJoy yet.
        let mut p = profile();
        for s in &mut p.stacks {
            s.actions.clear();
        }
        let all = Axis::ALL.to_vec();
        let here = sidestick_core::stack_edit::ThisPc {
            set_up: (1..=2).map(|d| (VJoyId(d), all.clone())).collect(),
            left_alone: [VJoyId(1)].into(),
            rests: Default::default(),
        };
        let x = look(0, STICK, Control::Axis(Axis::X));
        let v = |here| {
            super::build(
                Some(&p),
                &bindings(),
                x,
                &[],
                &[],
                &Default::default(),
                here,
            )
        };
        let places = |v: DeviceView| (v.splits[0].to.map(|a| a.device), v.vjoy_for);
        let (one, two) = (VJoyId(1), VJoyId(2));
        assert_eq!(places(v(&here)), ([two; 2], Some(two)));
        assert_eq!(places(v(&Default::default())), ([one; 2], Some(one)));
    }

    use sidestick_core::bindings::{Binding, Fingerprint};
    use sidestick_core::config::parse_profile;
    use sidestick_core::input::Axis;
    use sidestick_core::output::{VJoyAxis, VJoyButton, VJoyId};
    use sidestick_core::stack_edit::{NewAction, StackEdit};

    const STICK: &str = "00000000-0000-0000-0000-000000000001";
    const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";

    fn id(s: &str) -> DeviceId {
        DeviceId(s.parse().unwrap())
    }

    fn bindings() -> Bindings {
        let device = |s: &str, label: &str| Binding {
            id: id(s),
            label: label.into(),
            fingerprint: Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: label.into(),
                serial: None,
                interface: None,
                path: None,
                axes: vec![Axis::X, Axis::Y],
                buttons: 4,
                hats: 1,
            },
            leds: Default::default(),
            led_layout: Default::default(),
            led_groups: Vec::new(),
            group_colors: Default::default(),
            next_group: 1,
            no_leds: false,
            calibration: Default::default(),
            not_used: false,
            buzz: false,
            color: None,
            pick: None,
        };
        // Their colors as a load gives them.
        let mut b = Bindings {
            devices: vec![device(STICK, "WarBRD"), device(THROTTLE, "VMAX throttle")],
            ..Default::default()
        };
        b.fill_colors();
        b
    }

    /// Default → Combat → Missile. The stick's X: vJoy 1 X with a curve and two zones in Default; button 1 a
    /// vJoy button in Default, another in Combat; the throttle's Y drives vJoy 1 X too.
    fn profile() -> Profile {
        let text = format!(
            r#"
format = 1

[profile]
name = "Test"

[[mode]]
id = "m1"
name = "Combat"
[[mode]]
id = "m2"
name = "Missile"
parent = "m1"

[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
curve = {{ expo = 0.3 }}
[[stack.action]]
zone = {{ id = "z5", name = "Low", in = [0, 2.5] }}
[[stack.action]]
zone = {{ id = "z6", name = "High", in = [97.5, 100] }}

[[stack]]
from = {{ zone = "z6" }}
[[stack.action]]
to = {{ vjoy = 1, button = 21 }}

[[stack]]
from = {{ zone = "z5" }}
[[stack.action]]
to = {{ vjoy = 1, button = 20 }}

[[stack]]
from = {{ device = "{STICK}", button = 1 }}
[[stack.action]]
to = {{ vjoy = 1, button = 1 }}

[[stack]]
mode = "m1"
from = {{ device = "{STICK}", button = 1 }}
when = [{{ device = "{STICK}", button = 2 }}]
[[stack.action]]
to = {{ vjoy = 1, button = 2 }}
[[stack.action]]
switch = {{ temporary = "m2" }}

[[stack]]
from = {{ device = "{THROTTLE}", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
"#
        );
        parse_profile(&text).unwrap()
    }

    /// A "used by N" hover line (DESIGN.md "Tutorials"): device › input, the mode when not the one edited, another
    /// profile by its name; a zone's stack names its axis then the zone.
    #[test]
    fn a_use_line_reads_as_the_location_bar() {
        let p = profile();
        let bs = bindings();
        // Stack 4: the stick's button 1 in Combat (m1, ModeId 1).
        let combat = use_line(&p, &bs, 4, Some(ModeId::DEFAULT), None).unwrap();
        assert_eq!(combat.device, "WarBRD");
        assert_eq!(combat.input, UseInput::Control(Control::Button(1)));
        assert_eq!(combat.mode.as_deref(), Some("Combat"));
        assert_eq!(combat.profile, None);
        let edited = use_line(&p, &bs, 4, Some(ModeId(1)), Some("Other")).unwrap();
        assert_eq!(edited.mode, None);
        assert_eq!(edited.profile.as_deref(), Some("Other"));
        // Stack 1: zone High's own stack, on the stick's X.
        let zone = use_line(&p, &bs, 1, Some(ModeId::DEFAULT), None).unwrap();
        assert_eq!(zone.device, "WarBRD");
        assert_eq!(
            zone.input,
            UseInput::Zone {
                axis: Some(Control::Axis(Axis::X)),
                name: "High".into()
            }
        );
        // The Combat stack's condition reads button 2, not a zone: no zone lists it.
        let view = build(Some(&p), &bs, look(0, STICK, Control::Axis(Axis::X)), &[]);
        let zones = &view.stack.as_ref().unwrap().blocks[0].zones;
        assert!(zones.iter().all(|z| z.uses.len() == z.used_by));
    }

    fn look(mode: usize, device: &str, input: Control) -> Look {
        Look {
            // The test profile's modes are m1, m2, m3 in that order.
            mode: Some(sidestick_core::profile::ItemId(mode as u32)),
            device: Some(id(device)),
            input: Some(input),
            live: false,
            held: false,
        }
    }

    /// The LED layer: through Combat, an LED its group paints there, one from Default, one from the device's own
    /// colors, the live button's mark (its `off` color: always shown); in the device's own colors an LED's own color over
    /// its group's.
    #[test]
    fn the_led_layer_says_what_shows_and_where_from() {
        use sidestick_core::led::{Color, DeviceLed, LedState};
        use sidestick_core::profile::LedTarget;
        use sidestick_gui::model::PaintFrom;
        let mut bs = bindings();
        let t = id(THROTTLE);
        let led = |s: &str| -> sidestick_core::led::LedId { s.parse().unwrap() };
        let (red, green, white) = (
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(255, 255, 255),
        );
        let g = bs.devices[1]
            .group_leds(&[led("onboard:1"), led("onboard:2")], "Weapons", |_| false)
            .unwrap();
        bs.devices[1].group_colors.insert(g, green);
        bs.devices[1].leds.insert(led("onboard:2"), white);
        bs.devices[1].leds.insert(led("onboard:9"), white);
        let mut p = profile();
        p.stacks[3].actions.push(
            parse_profile(&format!(
                "format = 1\n[profile]\nname = \"x\"\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = 3 }}\n\
                 [[stack.action]]\nto = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"red\", off = \"blue\" }}\n"
            ))
            .unwrap()
            .stacks[0]
                .actions[0]
                .clone(),
        );
        sidestick_core::led_layout::mount_groups(&mut p, &bs);
        p.set_mode_led(
            ModeId(1),
            LedTarget::Group { device: t, id: g },
            Some(LedState::Solid(red)),
        );
        p.set_mode_led(
            ModeId::DEFAULT,
            LedTarget::Led(DeviceLed {
                device: t,
                led: led("onboard:4"),
            }),
            Some(LedState::Solid(white)),
        );
        let view = build(Some(&p), &bs, look(1, STICK, Control::Button(1)), &[]);
        let canvas = view.leds.iter().find(|c| c.device == t).unwrap();
        let spot = |s: &str| canvas.spots.iter().find(|x| x.led == led(s)).unwrap();
        let m1 = spot("onboard:1").mode.clone().unwrap();
        assert_eq!(m1.from, PaintFrom::Here);
        assert_eq!(m1.group.as_deref(), Some("Weapons"));
        assert!(
            matches!(spot("onboard:4").mode.as_ref().unwrap().from, PaintFrom::Mode(ref m) if m.name == "Default")
        );
        assert_eq!(
            spot("onboard:9").mode.as_ref().unwrap().from,
            PaintFrom::AllProfiles
        );
        assert!(spot("onboard:5").mode.is_none());
        // The LED action is on button 1's Default stack; Combat has its own stack for button 1, without one.
        assert!(spot("onboard:3").used_by.is_none());
        let in_default = build(Some(&p), &bs, look(0, STICK, Control::Button(1)), &[]);
        let c0 = in_default.leds.iter().find(|c| c.device == t).unwrap();
        let used = c0
            .spots
            .iter()
            .find(|x| x.led == led("onboard:3"))
            .unwrap()
            .used_by;
        assert_eq!(
            used.map(|u| (u.control, u.held_only)),
            Some((Control::Button(1), false))
        );
        // The device's own colors: its own white over the group's green; the group's base color on its line.
        assert_eq!(
            spot("onboard:2").base.as_ref().unwrap().show,
            LedState::Solid(white)
        );
        assert_eq!(
            spot("onboard:1").base.as_ref().unwrap().group.as_deref(),
            Some("Weapons")
        );
        assert_eq!(canvas.groups[0].base, Some(green));
        assert_eq!(canvas.groups[0].here, Some(LedState::Solid(red)));
        assert!(canvas.copy.is_none() && !canvas.setup_done);
        // Set as "Not used": no canvas, so no LED picker offers it.
        bs.devices[1].not_used = true;
        let view = build(Some(&p), &bs, look(1, STICK, Control::Button(1)), &[]);
        assert!(!view.leds.iter().any(|c| c.device == t));
    }

    /// What lights a key, in the mode looked through: LED actions and conditions' lights, the last look of each there; one turned off
    /// or in another mode is left out.
    #[test]
    fn what_lights_a_screens_key() {
        const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";
        let key = format!("{{ device = \"{DECK}\", led = \"key:12\" }}");
        let mut p = parse_profile(&format!(
            r#"
format = 2

[profile]
name = "Lit"

[[mode]]
id = "m1"
name = "Trim"

[[stack]]
from = {{ device = "{DECK}", button = 12 }}
[[stack.action]]
screen = {{ on = {{ device = "{DECK}", button = 12 }}, text = "Gear", leds = [{{ targets = [{{ this_key = true }}], color = "green" }}] }}

[[stack.action]]
leds = [{{ targets = [{{ this_key = true }}], color = "orange" }}]

[[stack]]
from = {{ device = "{STICK}", button = 1 }}
[[stack.action]]
leds = [{{ targets = [{key}], color = "red" }}, {{ wait_ms = 1000 }}, {{ targets = [{key}], color = "yellow" }}]

[[stack]]
from = {{ device = "{STICK}", button = 2 }}
mode = "m1"
[[stack.action]]
leds = [{{ targets = [{key}], color = "blue" }}]

[[stack]]
from = {{ device = "{STICK}", button = 3 }}
[[stack.action]]
enabled = false
leds = [{{ targets = [{key}], color = "white" }}]
"#
        ))
        .unwrap();
        let mut bs = bindings();
        let mut deck = bs.devices[0].clone();
        deck.id = DeviceId(DECK.parse().unwrap());
        deck.fingerprint.vid = sidestick_core::brand::LOUPEDECK_VID;
        deck.fingerprint.pid = sidestick_core::brand::LOUPEDECK_LIVE_PID;
        bs.devices.push(deck);
        sidestick_core::axis_rest::mount(&mut p, &bs);
        let lit = |mode| {
            let view = build(Some(&p), &bs, look(mode, DECK, Control::Button(12)), &[]);
            (view.screens.lit.iter())
                .map(|l| {
                    (
                        l.at.input.control,
                        l.looks.iter().flatten().next().cloned().unwrap(),
                    )
                })
                .collect::<Vec<_>>()
        };
        let show = |n, c: &str| {
            let color = c.parse().unwrap();
            (
                Control::Button(n),
                sidestick_core::led::LedState::Solid(color),
            )
        };
        // Its own Screen is in the list: its window leaves it out.
        let default = [show(12, "green"), show(12, "orange"), show(1, "yellow")];
        assert_eq!(lit(0), default);
        assert_eq!(lit(1), [&default[..], &[show(2, "blue")]].concat());
        // Where a light goes, by input: its LED action, on or not, in its own mode.
        let stacks = |mode| {
            let view = build(Some(&p), &bs, look(mode, DECK, Control::Button(12)), &[]);
            (view.screens.stacks.iter())
                .map(|s| {
                    let led = s.led.as_ref().map(|(i, a)| (*i, a.enabled));
                    (s.at.input.control, s.mode.name.clone(), led, s.alone)
                })
                .collect::<Vec<_>>()
        };
        let there = |n, mode: &str, led, alone| (Control::Button(n), mode.into(), led, alone);
        let trim = stacks(1);
        for s in [
            there(12, "Default", Some((1, true)), false),
            there(1, "Default", Some((0, true)), true),
            there(2, "Trim", Some((0, true)), true),
            there(3, "Default", Some((0, false)), true),
        ] {
            assert!(trim.contains(&s), "{s:?} in {trim:?}");
        }
        assert_eq!(stacks(0).len(), 3, "Trim's own isn't in charge");
    }

    /// A light on a key's part: a line per part, off then on, named by the key; a zone and a button that moves an axis for "+".
    #[test]
    fn a_keys_parts_are_lit_apart_and_named_by_the_key() {
        const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";
        let part = |p: &str| format!("{{ device = \"{DECK}\", led = \"key:12{p}\" }}");
        let (ring, data, key) = (part(":ring"), part(":data"), part(""));
        let mut p = parse_profile(&format!(
            r#"
format = 2

[profile]
name = "Parts"

[[device]]
id = "{DECK}"

[[stepped_axis]]
id = "sa2"
name = "Trim"
up = {{ device = "{STICK}", button = 8 }}
down = {{ device = "{STICK}", button = 9 }}
clicks = 20

[[stack]]
from = {{ device = "{STICK}", button = 1 }}
[[stack.action]]
leds = [{{ targets = [{ring}], color = "red" }}]
toggle = true
leds_off = [{{ targets = [{ring}], color = "green" }}, {{ targets = [{key}], color = "blue" }}]

[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
zone = {{ id = "z3", name = "Low", in = [0, 10] }}

[[stack]]
from = {{ device = "{STICK}", button = 2 }}
[[stack.action]]
leds = [{{ targets = [{data}], color = "red" }}]
"#
        ))
        .unwrap();
        let mut bs = bindings();
        let mut deck = bs.devices[0].clone();
        deck.id = DeviceId(DECK.parse().unwrap());
        deck.fingerprint.vid = sidestick_core::brand::LOUPEDECK_VID;
        deck.fingerprint.pid = sidestick_core::brand::LOUPEDECK_LIVE_PID;
        deck.name_led("key:12".parse().unwrap(), "Gear");
        bs.devices.push(deck);
        sidestick_core::axis_rest::mount(&mut p, &bs);
        let view = build(Some(&p), &bs, look(0, STICK, Control::Button(1)), &[]);
        let lit: Vec<_> = (view.screens.lit.iter())
            .map(|l| {
                let [off, on] = l.looks.each_ref().map(Option::is_some);
                (l.at.input.control, l.part, off, on, l.rank)
            })
            .collect();
        let one = Control::Button(1);
        assert_eq!(
            lit,
            [
                (one, KeyPart::Background, true, false, 1),
                (one, KeyPart::Ring, true, true, 3),
                (Control::Button(2), KeyPart::Data, false, true, 3),
            ]
        );
        assert_eq!(view.screens.zones.len(), 1);
        assert_eq!(view.screens.steps.len(), 2);
        let line = |n| {
            let line = (view.inputs.iter()).find(|i| i.control == Control::Button(n));
            match &line.unwrap().summary.main {
                Some(Target::Led { led, part, .. }) => (led.clone(), *part),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(line(1), (LedCalled::Name("Gear".into()), KeyPart::Ring));
        assert_eq!(line(2), (LedCalled::Name("Gear".into()), KeyPart::Data));
    }

    /// A light through a group in one list and on the key itself in the other ranks by the list that plays, as in the engine (EDGE_CASES
    /// G7): "on" through the group is under another input's own.
    #[test]
    fn a_light_is_ranked_by_the_list_that_plays() {
        const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";
        let key = format!("{{ device = \"{DECK}\", led = \"key:12\" }}");
        let group = format!("{{ device = \"{DECK}\", group = \"g3\" }}");
        let mut p = parse_profile(&format!(
            r#"
format = 2

[profile]
name = "Ranks"
own_led_groups = ["{DECK}"]

[[device]]
id = "{DECK}"

[[led_group]]
id = "g3"
name = "Gear"
device = "{DECK}"
leds = ["key:12"]

[[stack]]
from = {{ device = "{STICK}", button = 1 }}
[[stack.action]]
leds = [{{ targets = [{group}], color = "red" }}]
toggle = true
leds_off = [{{ targets = [{key}], color = "green" }}]

[[stack]]
from = {{ device = "{STICK}", button = 2 }}
[[stack.action]]
leds = [{{ targets = [{key}], color = "red" }}]
toggle = true
leds_off = [{{ targets = [{group}], color = "green" }}]
"#
        ))
        .unwrap();
        let mut bs = bindings();
        let mut deck = bs.devices[0].clone();
        deck.id = DeviceId(DECK.parse().unwrap());
        deck.fingerprint.vid = sidestick_core::brand::LOUPEDECK_VID;
        deck.fingerprint.pid = sidestick_core::brand::LOUPEDECK_LIVE_PID;
        bs.devices.push(deck);
        sidestick_core::axis_rest::mount(&mut p, &bs);
        let view = build(Some(&p), &bs, look(0, STICK, Control::Button(1)), &[]);
        let lit: Vec<_> = (view.screens.lit.iter())
            .map(|l| (l.at.input.control, l.rank, l.group.as_deref()))
            .collect();
        // The group is named on both: "×" on either would change lights not seen here.
        let gear = Some("Gear");
        assert_eq!(
            lit,
            [(Control::Button(1), 2, gear), (Control::Button(2), 3, gear)]
        );
    }

    /// "This key" on an input with no light of its own (EDGE_CASES G29): one that lights another LED too reads as that LED in the
    /// list.
    #[test]
    fn this_key_with_no_light_names_the_led_that_lights() {
        let this = "{ this_key = true }";
        let real = format!("{{ device = \"{THROTTLE}\", led = \"onboard:3\" }}");
        let on = |button, targets: String| {
            format!(
                "\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = {button} }}\n\
                 [[stack.action]]\nleds = [{{ targets = [{targets}], color = \"red\" }}]\n"
            )
        };
        let p = parse_profile(&format!(
            "format = 2\n[profile]\nname = \"x\"\n{}{}",
            on(1, format!("{this}, {real}")),
            on(2, this.to_string()),
        ))
        .unwrap();
        let bs = bindings();
        let view = build(Some(&p), &bs, look(0, STICK, Control::Button(1)), &[]);
        let named = |n| {
            let line = (view.inputs.iter()).find(|i| i.control == Control::Button(n));
            match &line.unwrap().summary.main {
                Some(Target::Led { led, more, .. }) => (led.clone(), *more),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(
            named(1),
            (LedCalled::Unnamed("onboard:3".parse().unwrap()), 1)
        );
        assert_eq!(named(2), (LedCalled::ThisKey, 0));
    }

    /// A trim beside a saturation under its output, "Trim of" on its knob, whose Screen has "What the game gets" with no output of its
    /// own (DESIGN.md "Trim", points 7 and 8).
    #[test]
    fn a_trim_shows_under_its_output_and_on_its_knob() {
        let text = format!(
            r#"
format = 1
[profile]
name = "t"
next_id = 9
[[device]]
id = "{THROTTLE}"
[[merge]]
id = "mg3"
name = "Both"
from = [{{ device = "{STICK}", axis = "x" }}, {{ device = "{STICK}", axis = "y" }}]
how = "max"
modes = {{ m4 = false }}
[[mode]]
id = "m4"
name = "Flight"
[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
mode = "m4"
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
trim = {{ vjoy = 1, axis = "x" }}
max = 20
by = {{ device = "{THROTTLE}", axis = "z" }}
invert = true
[[stack]]
from = {{ device = "{THROTTLE}", axis = "z" }}
[[stack.action]]
screen = {{ on = {{ device = "{THROTTLE}", button = 9 }}, value = "output", name = "Trim" }}
"#
        );
        let p = parse_profile(&text).unwrap();
        let of = |device, control| build(Some(&p), &bindings(), look(4, device, control), &[]);
        let v = of(STICK, Control::Axis(Axis::X));
        let g = &v.stack.as_ref().unwrap().blocks[0].groups;
        assert_eq!(
            (g.len(), g[0].actions.len(), g[0].modifiers.len()),
            (1, 1, 2)
        );
        assert!(
            matches!(
                &g[0].modifiers[1].how,
                How::Trim {
                    max: 20,
                    by: Some(_),
                    invert: true
                }
            ),
            "{:?}",
            g[0].modifiers[1].how
        );
        let line = |v: &DeviceView, c| v.inputs.iter().find(|i| i.control == c).cloned().unwrap();
        let more = line(&v, Control::Axis(Axis::X)).summary.more;
        assert_eq!(more, [(Piece::Saturations, 1), (Piece::Trims, 1)]);
        let id = |d: &str| DeviceId(d.parse().unwrap());
        let axes: Vec<_> = v.trims[0]
            .axes
            .iter()
            .map(|i| (i.device == id(STICK), i.control))
            .collect();
        assert_eq!(v.trims.len(), 1);
        assert!(axes.contains(&(true, Control::Axis(Axis::X))), "{axes:?}");
        assert_eq!(axes.len(), 2, "itself and the merge it's in");
        let knob = Control::Axis(Axis::Z);
        let v = of(THROTTLE, knob);
        assert_eq!(
            v.moves.iter().map(|m| m.kind).collect::<Vec<_>>(),
            [ModifierKind::Trim]
        );
        assert_eq!(line(&v, knob).moves, [ModifierKind::Trim]);
        assert_eq!(
            v.screens.lines[0].of,
            sidestick_gui::model::ScreenValue::Output
        );
    }

    /// The Screen actions seen from their screens, in the mode looked through, and a key's own lines (DESIGN.md "The Screen action").
    #[test]
    fn the_screens_of_the_mode_looked_through() {
        use sidestick_core::screen::ScreenId;
        use sidestick_gui::model::ScreenValue;
        const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";
        let on = format!("on = {{ device = \"{DECK}\", button = 12 }}");
        let p = parse_profile(&format!(
            r#"
format = 1

[profile]
name = "Screens"

[[mode]]
id = "m1"
name = "Trim"

[[stack]]
from = {{ device = "{DECK}", button = 12 }}
[[stack.action]]
screen = {{ {on}, text = "Trim off" }}

[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
mode = "m1"
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
screen = {{ {on}, value = "output", name = "Trim" }}

[[stack]]
from = {{ device = "{STICK}", button = 2 }}
[[stack.action]]
screen = {{ text = "Fire" }}
"#
        ))
        .unwrap();
        let mut bs = bindings();
        let mut deck = bs.devices[0].clone();
        deck.id = DeviceId(DECK.parse().unwrap());
        deck.label = "Loupedeck Live".into();
        deck.fingerprint.vid = sidestick_core::brand::LOUPEDECK_VID;
        deck.fingerprint.pid = sidestick_core::brand::LOUPEDECK_LIVE_PID;
        bs.devices.push(deck);
        let at = |mode| build(Some(&p), &bs, look(mode, DECK, Control::Button(12)), &[]);
        let screens = at(0).screens;
        assert_eq!(screens.devices.len(), 1, "the stick has none");
        assert_eq!(screens.devices[0].screens.len(), 18);
        assert_eq!(screens.devices[0].screens[4], ScreenId::Button(12));
        let ofs =
            |s: &sidestick_gui::model::Screens| s.lines.iter().map(|l| l.of).collect::<Vec<_>>();
        let (key, fire) = (ScreenValue::Axis, ScreenValue::Axis);
        assert_eq!(
            ofs(&screens),
            [key, fire],
            "the mode's isn't in charge in Default"
        );
        assert_eq!(ofs(&at(1).screens), [key, ScreenValue::Output, fire]);
        // Its own group, never "also driven by" another input's.
        let stack = at(1).stack.unwrap();
        let group = &stack.blocks[0].groups[0];
        assert_eq!((&group.target, group.also.len()), (&Target::Screen, 0));
        assert!(matches!(
            &group.actions[0].how,
            How::Screen { own: true, .. }
        ));
    }

    /// While On and following the devices, the view looks through the engine's top layer (live views step 5);
    /// a mode picked, through that one, whatever the engine's.
    #[test]
    fn following_the_devices_looks_through_the_engines_top_layer() {
        use sidestick_core::profile::ItemId;
        let p = profile();
        // Missile (m2) held over Default.
        let order = [ItemId(2), ItemId(0)];
        let following = Look {
            live: true,
            ..look(0, STICK, Control::Axis(Axis::X))
        };
        assert_eq!(
            build(Some(&p), &bindings(), following, &order).mode,
            ModeId(2)
        );
        // Picked Combat: it stays there.
        let picked = look(1, STICK, Control::Axis(Axis::X));
        assert_eq!(build(Some(&p), &bindings(), picked, &order).mode, ModeId(1));
        // Following, but nothing from the engine yet: the mode it had.
        assert_eq!(
            build(Some(&p), &bindings(), following, &[]).mode,
            ModeId::DEFAULT
        );
    }

    /// The editor opens on the action just added, never on a saturation or a trim that was there: Cancel would take that one away
    /// and leave the new one. Each kind first, another output below, the actions "+ Add" puts last.
    #[test]
    fn a_new_action_is_found_beside_a_saturation_or_a_trim() {
        use sidestick_core::modifier::{Modifier, ModifierKind};
        use sidestick_core::profile::ActionKind;
        use sidestick_gui::new_action::{modifier, next_of};
        let at = |block| StackAt {
            mode: ModeId(0),
            input: InputRef {
                device: DeviceId(STICK.parse().unwrap()),
                control: Control::Axis(Axis::X),
            },
            block,
        };
        let profile = |more: &str| {
            let text = format!(
                r#"
format = 1
[profile]
name = "t"
next_id = 9
[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
{more}"#
            );
            parse_profile(&text).unwrap()
        };
        let view = |p: &Profile| {
            let look = look(0, STICK, Control::Axis(Axis::X));
            build(Some(p), &bindings(), look, &[])
        };
        let below = "[[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\n";
        let kinds = [
            (ModifierKind::Saturation, NewAction::Saturation(0)),
            (ModifierKind::Trim, NewAction::Trim(0)),
        ];
        for more in ["", below] {
            for [first, second] in [kinds, [kinds[1], kinds[0]]] {
                let mut p = profile(more);
                for (kind, new) in [first, second] {
                    let was = view(&p);
                    assert_eq!(modifier(&was, at(0), 0, kind), None, "not shown yet");
                    p.edit_stack(at(0), StackEdit::Add(new)).unwrap();
                    let found = modifier(&view(&p), at(0), 0, kind).unwrap();
                    let there = Modifier::of(&p.stacks[0].actions[found]).unwrap();
                    let on = there.target.vjoy().unwrap().axis;
                    assert_eq!((there.kind, on), (kind, Axis::X));
                }
                // "+ Add", a Screen: after them all.
                let next = next_of(Some(&view(&p).stack.unwrap().blocks[0])).action;
                p.edit_stack(at(0), StackEdit::Add(NewAction::Screen(None)))
                    .unwrap();
                let kind = &p.stacks[0].actions[next].kind;
                assert!(matches!(kind, ActionKind::Screen(_)), "{more:?}: {kind:?}");
            }
        }
    }

    /// The click's own frame still shows the stack from before: what's at the new action's place then, a mode switch or the action
    /// under a Screen, isn't the one just added, and its editor must not open.
    #[test]
    fn a_new_action_is_not_what_was_at_its_place() {
        use sidestick_core::profile::ActionKind;
        use sidestick_gui::new_action::{added, next_of, shown_action};
        let text = format!(
            r#"
format = 1
[profile]
name = "t"
next_id = 9
[[mode]]
id = "m1"
name = "Fight"
[[stack]]
from = {{ device = "{STICK}", button = 1 }}
[[stack.action]]
to = {{ vjoy = 1, button = 1 }}
[[stack.action]]
switch = {{ temporary = "m1" }}
"#
        );
        let mut p = parse_profile(&text).unwrap();
        let at = StackAt {
            mode: ModeId(0),
            input: InputRef {
                device: DeviceId(STICK.parse().unwrap()),
                control: Control::Button(1),
            },
            block: 0,
        };
        let view = |p: &Profile| {
            let look = look(0, STICK, Control::Button(1));
            build(Some(p), &bindings(), look, &[])
        };
        // "+ Add": in the mode switch's place. Then the Screen group's "+": in the place of what comes after.
        for new in [NewAction::Key, NewAction::Screen(None)] {
            let before = view(&p);
            let index = next_of(Some(&before.stack.as_ref().unwrap().blocks[0])).action;
            let was = shown_action(&before, at, index);
            let kind = was.as_ref().map(|a| &a.kind);
            assert!(matches!(kind, Some(ActionKind::Switch(_))));
            assert_eq!(added(&before, at, index, was.as_ref()), None, "{new:?}");
            p.edit_stack(at, StackEdit::Add(new)).unwrap();
            let found = added(&view(&p), at, index, was.as_ref()).unwrap();
            assert_eq!(found, p.stacks[0].actions[index], "{new:?}");
            assert!(!matches!(found.kind, ActionKind::Switch(_)));
        }
        let before = view(&p);
        let screen = (p.stacks[0].actions.iter())
            .position(|a| matches!(a.kind, ActionKind::Screen(_)))
            .unwrap();
        let was = shown_action(&before, at, screen + 1);
        assert!(was.is_some());
        assert_eq!(added(&before, at, screen + 1, was.as_ref()), None);
        p.edit_stack(at, StackEdit::Add(NewAction::Another(screen)))
            .unwrap();
        let found = added(&view(&p), at, screen + 1, was.as_ref()).unwrap();
        assert!(matches!(found.kind, ActionKind::Screen(_)));
    }

    /// A preset's key, seen from each of its axes (DESIGN.md "A built-in screen"): one screen, its light listed once, its stack's line
    /// naming it; the key's own stack lists it with a link.
    #[test]
    fn a_presets_key_is_one_screen_for_its_axes() {
        use sidestick_core::modifier::ModifierKind;
        use sidestick_gui::model::{LitBy, ScreenValue};
        let stack = |axis: &str, more: &str| {
            format!(
                r#"
[[stack]]
from = {{ device = "{STICK}", axis = "{axis}" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "{axis}" }}
[[stack.action]]
{more}
by = {{ device = "{THROTTLE}", axis = "z" }}
screen = {{ on = {{ device = "{THROTTLE}", button = 12 }}, name = "Strength", leds = [{{ targets = [{{ this_key = true }}], color = "green" }}] }}
"#
            )
        };
        let linked = |axis: &str| {
            let it = format!(
                "saturation = {{ vjoy = 1, axis = \"{axis}\" }}\nsaturation_preset = \"Strength\""
            );
            stack(axis, &it)
        };
        let text = format!(
            "format = 1\n[profile]\nname = \"t\"\nnext_id = 9\n[[device]]\nid = \"{THROTTLE}\"\n{}{}{}",
            linked("x"),
            linked("y"),
            stack("z", "trim = { vjoy = 1, axis = \"z\" }")
        );
        let p = parse_profile(&text).unwrap();
        let mut b = bindings();
        // The throttle stands for a Loupedeck: its screens.
        let deck = &mut b.devices[1].fingerprint;
        deck.vid = sidestick_core::brand::LOUPEDECK_VID;
        deck.pid = sidestick_core::brand::LOUPEDECK_LIVE_PID;
        let view = |control| build(Some(&p), &b, look(0, STICK, control), &[]);
        let v = view(Control::Axis(Axis::X));
        let lines = &v.screens.lines;
        assert_eq!(lines.len(), 3);
        let place = |i: usize| (lines[i].at, lines[i].index);
        assert_eq!(lines[0].one_with, [place(1)]);
        assert_eq!(lines[1].one_with, [place(0)]);
        assert_eq!(lines[2].one_with, [], "the trim is a second one there");
        let ofs: Vec<_> = lines.iter().map(|l| l.of).collect();
        let amount = ScreenValue::Amount;
        assert_eq!(
            ofs,
            [
                amount(ModifierKind::Saturation),
                amount(ModifierKind::Saturation),
                amount(ModifierKind::Trim)
            ]
        );
        let lit: Vec<_> = (v.screens.lit.iter())
            .filter(|l| l.by == LitBy::Screen)
            .map(|l| (l.at, l.index.unwrap()))
            .collect();
        assert_eq!(lit, [place(0), place(2)]);
        let w = sidestick_gui::i18n::Words::english();
        let line = &v.stack.as_ref().unwrap().blocks[0].groups[0].modifiers[0];
        let said = sidestick_gui::describe::how(&w, line);
        assert!(said.ends_with("± 30 %, on Button 12"), "{said}");
    }

    /// A saturation under its output's curves, wherever it sits, and "Saturation of" on what moves it (DESIGN.md "Saturation").
    #[test]
    fn a_saturation_shows_under_its_output_and_on_its_knob() {
        let text = format!(
            r#"
format = 1
[profile]
name = "t"
next_id = 9
[[device]]
id = "{THROTTLE}"
[[mode]]
id = "m1"
name = "Combat"
[[stepped_axis]]
id = "sa2"
name = "Strength"
up = {{ device = "{THROTTLE}", button = 1 }}
down = {{ device = "{THROTTLE}", button = 2 }}
clicks = 20
[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "x" }}
max = 40
by = {{ stepped_axis = "sa2" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack]]
from = {{ device = "{STICK}", axis = "y" }}
mode = "m1"
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "y" }}
by = {{ stepped_axis = "sa2" }}
"#
        );
        let p = parse_profile(&text).unwrap();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let line = v
            .inputs
            .iter()
            .find(|i| i.control == Control::Axis(Axis::X));
        assert_eq!(line.unwrap().summary.more, [(Piece::Saturations, 1)]);
        assert!(v.moves.is_empty() && line.unwrap().moves.is_empty());
        let g = &v.stack.as_ref().unwrap().blocks[0].groups;
        assert_eq!((g.len(), g[0].actions.len()), (1, 1), "one output");
        assert_eq!(g[0].modifiers[0].index, 0);
        assert_eq!(
            g[0].modifiers[0].how,
            How::Saturation {
                max: 40,
                by: Some(Driver::Stepped("Strength".into())),
                preset: None,
                linked: 0
            }
        );
        // The knob, by either of its buttons: both axes, the one of another mode with its mode.
        let knob = look(0, THROTTLE, Control::Button(2));
        let v = build(Some(&p), &bindings(), knob, &[]);
        let modes: Vec<_> = (v.moves.iter())
            .map(|s| (s.at.control, s.place.mode.as_deref()))
            .collect();
        assert_eq!(
            modes,
            [
                (Control::Axis(Axis::X), None),
                (Control::Axis(Axis::Y), Some("Combat"))
            ]
        );
        let on = |n| v.inputs.iter().find(|i| i.control == Control::Button(n));
        for n in 1..=2 {
            assert_eq!(on(n).unwrap().moves, [ModifierKind::Saturation]);
        }
        assert!(on(3).unwrap().moves.is_empty());
        assert_eq!(v.stepped[0].moves.len(), 2, "said before deleting it");
    }

    /// "Set an axis to…" and a cycle's rows that do (DESIGN.md "Set an axis"): their cards say the axis by its name, an axis gone its
    /// warning (EDGE_CASES T21), and deleting the axis how many buttons set it.
    #[test]
    fn a_button_that_sets_an_axis_says_which_and_where() {
        let text = format!(
            r#"
format = 2
[profile]
name = "t"
next_id = 9
[[stepped_axis]]
id = "sa2"
name = "Strength"
up = {{ device = "{THROTTLE}", button = 1 }}
down = {{ device = "{THROTTLE}", button = 2 }}
clicks = 100
[[stack]]
from = {{ device = "{THROTTLE}", button = 3 }}
[[stack.action]]
rows = [
  {{ steps = [{{ set_axis = {{ stepped_axis = "sa2", to = 21 }} }}] }},
  {{ steps = [{{ set_axis = {{ stepped_axis = "sa2", to = -15 }} }}] }},
]
[[stack.action]]
set_axis = {{ stepped_axis = "sa2", to = 0 }}
press = "long"
[[stack]]
from = {{ device = "{THROTTLE}", button = 4 }}
[[stack.action]]
set_axis = {{ stepped_axis = "sa2", to = 50 }}
"#
        );
        let mut p = parse_profile(&text).unwrap();
        let w = sidestick_gui::i18n::Words::english();
        let cards = |p: &Profile| -> Vec<(String, String)> {
            let button = look(0, THROTTLE, Control::Button(3));
            let v = build(Some(p), &bindings(), button, &[]);
            let groups = &v.stack.as_ref().unwrap().blocks[0].groups;
            (groups.iter())
                .map(|g| {
                    let how = sidestick_gui::describe::how(&w, &g.actions[0]);
                    (sidestick_gui::describe::target(&w, &g.target), how)
                })
                .collect()
        };
        let said = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            cards(&p),
            [
                said("Cycle", "Strength: 21 % → -15 %"),
                said("Strength to 0 %", "long press")
            ]
        );
        let v = build(Some(&p), &bindings(), Look::default(), &[]);
        assert_eq!(v.stepped[0].set_by, 2, "two buttons, one of them twice");
        p.delete_stepped(0).unwrap();
        assert_eq!(
            cards(&p),
            [
                said("Cycle", "No axis 21 % → No axis -15 %"),
                said("Set an axis to…", "long press")
            ]
        );
    }

    /// A removed device's own axes, for the question on adding it back (EDGE_CASES P25): what they move elsewhere, the merge that reads
    /// one; not what's on a merge or an axis that goes too.
    #[test]
    fn a_removed_devices_own_axes_say_what_they_move() {
        use sidestick_core::modifier::ModifierKind;
        let knob = |id: &str, name: &str, n: u16| {
            format!(
                "[[stepped_axis]]\nid = \"{id}\"\nname = \"{name}\"\nup = {{ device = \"{THROTTLE}\", button = {n} }}\ndown = {{ device = \"{THROTTLE}\", button = {} }}\nclicks = 20\n",
                n + 1
            )
        };
        let moved = |kind: &str, axis: &str, by: &str| {
            format!(
                "[[stack.action]]\n{kind} = {{ vjoy = 1, axis = \"{axis}\" }}\nby = {{ stepped_axis = \"{by}\" }}\n"
            )
        };
        let p = parse_profile(&format!(
            "format = 1\n[profile]\nname = \"t\"\nnext_id = 30\n{}{}{}\
             [[merge]]\nid = \"mg9\"\nname = \"Both\"\nfrom = [{{ device = \"{STICK}\", axis = \"y\" }}, {{ stepped_axis = \"sa2\" }}]\nhow = \"max\"\n\
             [[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n{}{}\
             [[stack]]\nfrom = {{ merge = \"mg9\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"y\" }}\n{}\
             [[stack]]\nfrom = {{ device = \"{STICK}\", button = 5 }}\n[[stack.action]]\nset_axis = {{ stepped_axis = \"sa1\", to = 0 }}\n\
             [[stack.action]]\nset_axis = {{ stepped_axis = \"sa3\", to = 0 }}\n\
             [[stack]]\nfrom = {{ device = \"{STICK}\", button = 6 }}\n[[stack.action]]\nrows = [\n\
             {{ steps = [{{ vjoy = 1, button = 21 }}] }},\n{{ steps = [{{ set_axis = {{ stepped_axis = \"sa2\", to = 21 }} }}] }},\n]\n",
            knob("sa1", "Axis", 27),
            knob("sa2", "Merged", 29),
            knob("sa3", "Axis 2", 31),
            moved("trim", "x", "sa1"),
            moved("saturation", "x", "sa3"),
            moved("saturation", "y", "sa3"),
        ))
        .unwrap();
        let own = own_axes(&p, &bindings(), id(THROTTLE)).unwrap();
        assert_eq!(own.names, ["Axis", "Merged", "Axis 2"]);
        assert_eq!(own.merges, ["Both"]);
        assert_eq!(own.set_by, 2, "two buttons, a cycle's row too");
        let kinds: Vec<_> = own.moves.iter().map(|m| m.kind).collect();
        assert_eq!(kinds, [ModifierKind::Trim, ModifierKind::Saturation]);
        assert!(own.breaks.is_empty());
        assert_eq!(own_axes(&p, &bindings(), id(STICK)), None);
    }

    /// Two of its axes in one merge, another's between them: each merge is named once.
    #[test]
    fn a_merge_of_two_own_axes_is_named_once() {
        let knob = |n: u16| {
            format!(
                "[[stepped_axis]]\nid = \"sa{n}\"\nname = \"Axis {n}\"\nup = {{ device = \"{THROTTLE}\", button = {} }}\ndown = {{ device = \"{THROTTLE}\", button = {} }}\nclicks = 20\n",
                25 + 2 * n,
                26 + 2 * n
            )
        };
        let merge = |id: &str, a: &str, b: &str| {
            format!(
                "[[merge]]\nid = \"{id}\"\nname = \"{id}\"\nfrom = [{{ {a} }}, {{ {b} }}]\nhow = \"max\"\n"
            )
        };
        let own = |n: u16| format!("stepped_axis = \"sa{n}\"");
        let p = parse_profile(&format!(
            "format = 1\n[profile]\nname = \"t\"\nnext_id = 30\n{}{}{}{}{}",
            knob(1),
            knob(2),
            knob(3),
            merge("mg8", &own(1), &own(3)),
            merge(
                "mg9",
                &format!("device = \"{STICK}\", axis = \"y\""),
                &own(2)
            ),
        ))
        .unwrap();
        let own = own_axes(&p, &bindings(), id(THROTTLE)).unwrap();
        assert_eq!(own.merges, ["mg8", "mg9"]);
    }

    /// A merged source shows its merge's stack (DESIGN.md "Merges in the GUI and in modes"); not merged in a mode
    /// (its switch), its own on both: the axes keep their stacks while merged.
    #[test]
    fn a_merged_source_shows_its_merges_stack() {
        use sidestick_core::merge_edit::MergeSpec;
        use sidestick_core::profile::MergeHow;
        let mut p = profile();
        let stick_x = InputRef {
            device: id(STICK),
            control: Control::Axis(Axis::X),
        };
        let throttle_y = InputRef {
            device: id(THROTTLE),
            control: Control::Axis(Axis::Y),
        };
        let spec = MergeSpec {
            name: "Both".into(),
            from: [stick_x, throttle_y],
            how: MergeHow::Max,
        };
        p.create_merge(spec, Some(throttle_y)).unwrap();
        let b = bindings();
        let v = build(Some(&p), &b, look(0, STICK, Control::Axis(Axis::X)), &[]);
        let line = v
            .inputs
            .iter()
            .find(|l| l.control == Control::Axis(Axis::X))
            .unwrap();
        assert_eq!(
            line.merge.as_ref().map(|t| (t.name.as_str(), t.here)),
            Some(("Both", true))
        );
        let stack = v.stack.unwrap();
        assert_eq!(stack.input, merge_input(0));
        assert_eq!(stack.blocks[0].at.unwrap().input, merge_input(0));
        assert_eq!(v.merges.len(), 1);
        assert_eq!(v.axes.len(), 4);
        // Not merged in Combat (its switch): both axes run their own stacks there, inherited from Default.
        p.set_merged(0, ModeId(1), false).unwrap();
        let v = build(Some(&p), &b, look(1, STICK, Control::Axis(Axis::X)), &[]);
        assert_eq!(v.stack.as_ref().unwrap().input, stick_x);
        assert_eq!(v.stack.unwrap().merge.map(|t| t.here), Some(false));
        let v = build(Some(&p), &b, look(1, THROTTLE, Control::Axis(Axis::Y)), &[]);
        let line = v
            .inputs
            .iter()
            .find(|l| l.control == Control::Axis(Axis::Y))
            .unwrap();
        assert_eq!(line.merge.as_ref().map(|t| t.here), Some(false));
        assert!(line.merge.as_ref().is_some_and(|t| t.kept));
    }

    /// A button moving an axis by steps shows that axis's stack (DESIGN.md "Encoder to axis"); off in a mode, its own; a merge
    /// reading the axis above it.
    #[test]
    fn a_button_moving_an_axis_shows_that_axiss_stack() {
        let mut p = profile();
        let button = |n| InputRef {
            device: id(STICK),
            control: Control::Button(n),
        };
        let spec = SteppedSpec {
            name: "Trim".into(),
            up: button(2),
            down: button(3),
            reset: Some(button(4)),
            clicks: 100,
        };
        p.create_stepped(spec.clone()).unwrap();
        p.set_stepped(0, ModeId(1), false).unwrap();
        let b = bindings();
        let at = |b: &Bindings, p: &Profile, mode, n| {
            let control = Control::Button(n);
            let v = build(Some(p), b, look(mode, STICK, control), &[]);
            let line = v.inputs.iter().find(|l| l.control == control).cloned();
            (line.unwrap().stepped, v)
        };
        for (n, role) in [
            (2, SteppedRole::Up),
            (3, SteppedRole::Down),
            (4, SteppedRole::Reset),
        ] {
            let (tag, v) = at(&b, &p, 0, n);
            let tag = tag.unwrap();
            assert_eq!(
                (tag.name.as_str(), tag.role, tag.here),
                ("Trim", role, true)
            );
            let stack = v.stack.unwrap();
            assert_eq!(stack.input, stepped_input(0));
            assert_eq!(stack.stepped, Some(tag));
            // It splits as an axis does, and it's a source to merge.
            assert_eq!(v.splits.len(), 1);
            assert!(v.axes.iter().any(|a| a.input == stepped_input(0)));
            assert_eq!(v.stepped[0].spec, spec);
        }
        let (tag, v) = at(&b, &p, 1, 2);
        assert!(!tag.unwrap().here);
        assert!(v.stack.is_none_or(|s| s.input == button(2)));
        // A merge reading it: its buttons show the merge's stack, their line still says what they move.
        let stick_x = InputRef {
            device: id(STICK),
            control: Control::Axis(Axis::X),
        };
        let merge = sidestick_core::merge_edit::MergeSpec {
            name: "Trimmed".into(),
            from: [stick_x, stepped_input(0)],
            how: sidestick_core::profile::MergeHow::Max,
        };
        p.create_merge(merge, Some(stick_x)).unwrap();
        let (tag, v) = at(&b, &p, 0, 2);
        assert!(tag.is_some());
        assert_eq!(v.stepped[0].merge.as_deref(), Some("Trimmed"));
        assert_eq!(v.shown_on(merge_input(0)), stick_x);
        let stack = v.stack.unwrap();
        assert_eq!(stack.input, merge_input(0));
        assert!(stack.merge.is_some_and(|t| t.here));
    }

    /// Unmerged in a mode, the merge's stack drives nothing there: no "shared with" it on its axes' outputs (built from
    /// `Profile::overridden`).
    #[test]
    fn an_unmerged_merge_shares_no_output() {
        let text = format!(
            r#"
format = 1
[profile]
name = "t"
[[mode]]
id = "m3"
name = "Ground"

[[merge]]
id = "mg4"
name = "Brakes"
from = [{{ device = "{THROTTLE}", axis = "x" }}, {{ device = "{THROTTLE}", axis = "y" }}]
how = "max"

[[stack]]
from = {{ merge = "mg4" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}

[[stack]]
mode = "m3"
from = {{ device = "{THROTTLE}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}
"#
        );
        let p = parse_profile(&text).unwrap();
        let b = bindings();
        let also = |mode: usize| {
            let v = build(
                Some(&p),
                &b,
                look(mode, THROTTLE, Control::Axis(Axis::X)),
                &[],
            );
            let stack = v.stack.unwrap();
            stack.blocks[0].groups[0].also.clone()
        };
        // Ground: the left brake's own stack is nearer, unmerged (T9): the merge's inherited stack doesn't run.
        assert!(also(1).is_empty(), "{:?}", also(1));
    }

    #[test]
    fn the_tree_and_the_devices() {
        let v = build(Some(&profile()), &bindings(), Look::default(), &[]);
        let names: Vec<(&str, usize)> = v
            .modes
            .iter()
            .map(|l| (l.mode.name.as_str(), l.depth))
            .collect();
        assert_eq!(names, [("Default", 0), ("Combat", 1), ("Missile", 2)]);
        assert_eq!(v.mode, ModeId::DEFAULT);
        assert_eq!(v.device, Some(id(STICK)));
        // The first input with a stack.
        assert_eq!(v.input, Some(Control::Axis(Axis::X)));
        let inputs: Vec<Control> = v.inputs.iter().map(|i| i.control).collect();
        assert_eq!(inputs.len(), 2 + 4 + 1, "{inputs:?}");
    }

    #[test]
    fn inherited_inputs_come_from_up_the_tree() {
        let v = build(
            Some(&profile()),
            &bindings(),
            look(2, STICK, Control::Button(1)),
            &[],
        );
        let from = |c: Control| {
            v.inputs
                .iter()
                .find(|i| i.control == c)
                .and_then(|i| i.from.as_ref())
                .map(|m| m.name.clone())
        };
        // Looking through Missile: X from Default, button 1 from Combat, button 3 nothing.
        assert_eq!(from(Control::Axis(Axis::X)).as_deref(), Some("Default"));
        assert_eq!(from(Control::Button(1)).as_deref(), Some("Combat"));
        assert_eq!(from(Control::Button(3)), None);
        let stack = v.stack.unwrap();
        assert_eq!(stack.from.name, "Combat");
        let block = &stack.blocks[0];
        assert!(!block.when.is_empty());
        assert_eq!(
            block.groups[0].target,
            Target::VJoyButton(VJoyButton {
                device: VJoyId(1),
                button: 2
            })
        );
        let switch = block.switch.as_ref().unwrap();
        assert_eq!(switch.kind, SwitchKind::Temporary);
        assert_eq!(switch.mode.as_ref().unwrap().name, "Missile");
    }

    /// Output to the game, its axes: a game axis's line names its add-on and the axis (its label from the add-on's list),
    /// and the profile's game axes are what "+ Add" dims.
    #[test]
    fn a_game_axis_line_names_it() {
        let text = format!(
            "format = 1\n\n[profile]\nname = \"Axes\"\n\n[[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n\
             [[stack.action]]\nto = {{ game = \"fake\", game_axis = \"throttle\" }}\n"
        );
        let p = sidestick_core::config::parse_profile(&text).unwrap();
        let entry = |key: &str, label: &str| sidestick_gui::model::AxisEntry {
            key: key.into(),
            label: label.into(),
            category: None,
        };
        let addons = std::sync::Arc::new(vec![sidestick_gui::model::AddonCommands {
            device: sidestick_core::input::DeviceId::game("fake"),
            signature: "fake".into(),
            name: "Fake".into(),
            commands: Vec::new(),
            axes: vec![entry("throttle", "Throttle")],
            manages: false,
            away: Vec::new(),
            values: Default::default(),
        }]);
        let v = super::build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
            &[],
            &addons,
            &Default::default(),
        );
        assert_eq!(
            v.inputs[0].summary.main,
            Some(Target::GameAxis {
                addon: "Fake".into(),
                axis: "Throttle".into()
            })
        );
        assert_eq!(
            v.game_driven,
            [sidestick_core::game::command::GameAxis::new("fake", "throttle").unwrap()]
        );
    }

    /// "+ Add" lists only the add-ons the profile uses: none for a profile that doesn't, the one it
    /// lists under `[[game]]` otherwise.
    #[test]
    fn add_lists_only_the_profiles_add_ons() {
        let addons = std::sync::Arc::new(vec![sidestick_gui::model::AddonCommands {
            device: sidestick_core::input::DeviceId::game("fake"),
            signature: "fake".into(),
            name: "Fake".into(),
            commands: Vec::new(),
            axes: vec![sidestick_gui::model::AxisEntry {
                key: "throttle".into(),
                label: "Throttle".into(),
                category: None,
            }],
            manages: false,
            away: Vec::new(),
            values: Default::default(),
        }]);
        let view = |text: &str| {
            let p = sidestick_core::config::parse_profile(text).unwrap();
            super::build(
                Some(&p),
                &bindings(),
                look(0, STICK, Control::Axis(Axis::X)),
                &[],
                &[],
                &addons,
                &Default::default(),
            )
        };
        let bare = "format = 1\n\n[profile]\nname = \"Bare\"\n";
        assert!(view(bare).addon_commands.is_empty());
        let listed = format!("{bare}\n[[game]]\nname = \"fake\"\n");
        assert_eq!(view(&listed).addon_commands.len(), 1);
    }

    /// Two inputs on one game axis (C10, K10's own case inside the profile): each line says the other drives it too, and
    /// the earlier one never drives it (the later, unconditional, always wins), as on a vJoy axis.
    #[test]
    fn two_inputs_on_one_game_axis() {
        let text = format!(
            "format = 1\n\n[profile]\nname = \"Axes\"\n\n\
             [[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n\
             [[stack.action]]\nto = {{ game = \"fake\", game_axis = \"throttle\" }}\n\n\
             [[stack]]\nfrom = {{ device = \"{THROTTLE}\", axis = \"y\" }}\n\
             [[stack.action]]\nto = {{ game = \"fake\", game_axis = \"throttle\" }}\n"
        );
        let p = sidestick_core::config::parse_profile(&text).unwrap();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let group = &v.stack.unwrap().blocks[0].groups[0];
        assert_eq!(group.also.len(), 1, "the throttle's Y drives it too");
        assert!(
            group.actions[0].driven_by.is_some(),
            "the stick's never drives it"
        );
        let v = build(
            Some(&p),
            &bindings(),
            look(0, THROTTLE, Control::Axis(Axis::Y)),
            &[],
        );
        assert!(v.stack.unwrap().blocks[0].groups[0].always_wins);
    }

    #[test]
    fn the_summary_zones_and_the_footnote() {
        let v = build(
            Some(&profile()),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let x = &v.inputs[0];
        let vjoy_x = Target::VJoyAxis(VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        });
        assert_eq!(x.summary.main.as_ref(), Some(&vjoy_x));
        assert_eq!(x.summary.more, [(Piece::Curves, 1), (Piece::Zones, 2)]);
        let block = &v.stack.unwrap().blocks[0];
        assert_eq!(
            block.groups[0].actions[0].how,
            How::Axis {
                curve: CurveKind::Expo(0.3),
                preset: None,
                invert: false,
                part: None,
                rest: Default::default(),
            }
        );
        // vJoy 1 X is also driven by the throttle's Y, later and with no conditions: the stick's X never counts.
        assert!(!block.groups[0].always_wins);
        assert!(block.groups[0].actions[0].driven_by.is_some());
        assert_eq!(
            block.groups[0]
                .also
                .iter()
                .map(|(d, _)| d.clone())
                .collect::<Vec<_>>(),
            [Driver::Input {
                device: "VMAX throttle".into(),
                color: sidestick_core::profile::MODE_PALETTE[1],
                control: Control::Axis(Axis::Y)
            }]
        );
        let zones: Vec<(&str, usize)> = block
            .zones
            .iter()
            .map(|z| (z.name.as_str(), z.blocks.len()))
            .collect();
        assert_eq!(zones, [("Low", 1), ("High", 1)]);
        assert_eq!(
            block.zones[1].blocks[0].groups[0].target,
            Target::VJoyButton(VJoyButton {
                device: VJoyId(1),
                button: 21
            })
        );
    }

    #[test]
    fn a_zone_knows_the_modes_it_lives_in() {
        // Z11 c: a rename applies in every mode; the zone panel lists them when there are several.
        let mut p = profile();
        let x = p.stacks[0].input;
        p.copy_inherited(x, ModeId(1)).unwrap();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let block = &v.stack.unwrap().blocks[0];
        let modes: Vec<&[String]> = block.zones.iter().map(|z| z.modes.as_slice()).collect();
        assert_eq!(modes, [["Default", "Combat"], ["Default", "Combat"]]);
        let v = build(
            Some(&profile()),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        assert_eq!(v.stack.unwrap().blocks[0].zones[0].modes, ["Default"]);
    }

    /// Each line of the stack names its stack and its place in it, so an edit from the view reaches the
    /// action it was made on (the zone's own stack included).
    #[test]
    fn edits_from_the_view_reach_their_actions() {
        let mut p = profile();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let block = &v.stack.unwrap().blocks[0];
        let at = block.at.unwrap();
        assert_eq!(
            (at.mode, at.input.control, at.block),
            (ModeId(0), Control::Axis(Axis::X), 0)
        );
        let high = &block.zones[1];
        // Disabling the "High" zone from its heading's menu disables that zone action.
        p.edit_stack(at, StackEdit::Enable(high.action, false))
            .unwrap();
        let x = p
            .stacks
            .iter()
            .find(|s| s.input == at.input && s.mode == at.mode)
            .unwrap();
        assert!(matches!(&x.actions[high.action], a if !a.enabled
            && matches!(a.kind, ActionKind::Zone(z) if p.zones[z.zone].name == "High")));
        // The zone's own stack: a new vJoy button lands there.
        let zone_at = high.blocks[0].at.unwrap();
        p.edit_stack(zone_at, StackEdit::Add(NewAction::VJoyButton))
            .unwrap();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let high = &v.stack.unwrap().blocks[0].zones[1];
        assert!(!high.enabled);
        assert_eq!(
            high.blocks[0].groups.len(),
            2,
            "{:?}",
            high.blocks[0].groups
        );
    }

    /// "+ Add" › "Zone" › Key: the GUI finds the new zone by name (one none of the zones had before) and its key at
    /// index 0 of the zone's stack. Its number can't be told beforehand: saved and read back, the profile numbers
    /// zones in the order its file lists them (the rudder's new zone came back eighth).
    #[test]
    fn a_zones_first_key_is_found_by_name_after_a_save() {
        use sidestick_core::config::write_profile;
        use sidestick_core::stack_edit::NewZoneAction;
        let mut p = profile();
        let stack_at = |p: &Profile, axis| {
            let v = build(
                Some(p),
                &bindings(),
                look(0, STICK, Control::Axis(axis)),
                &[],
            );
            v.stack.and_then(|s| s.blocks.first().and_then(|b| b.at))
        };
        // A zone on Y first: its stack comes after X's in the file.
        let y = sidestick_core::stack_edit::StackAt {
            input: InputRef {
                control: Control::Axis(Axis::Y),
                ..stack_at(&p, Axis::X).unwrap().input
            },
            ..stack_at(&p, Axis::X).unwrap()
        };
        p.edit_stack(
            y,
            StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
        )
        .unwrap();
        let x = stack_at(&p, Axis::X).unwrap();
        let before: Vec<String> = p.zones.iter().map(|z| z.name.clone()).collect();
        let guessed = before.len();
        p.edit_stack(x, StackEdit::Add(NewAction::Zone(NewZoneAction::Key)))
            .unwrap();
        let p = parse_profile(&write_profile(&p)).unwrap();
        let v = build(
            Some(&p),
            &bindings(),
            look(0, STICK, Control::Axis(Axis::X)),
            &[],
        );
        let block = &v.stack.unwrap().blocks[0];
        let new = (block.zones.iter())
            .find(|z| !before.contains(&z.name))
            .expect("the new zone, by name");
        // The trap: it isn't the next number any more.
        assert_ne!(new.zone, guessed);
        let zb = (new.blocks.iter())
            .find(|b| b.at.is_some_and(|at| at.mode == x.mode))
            .unwrap();
        let key = (zb.groups.iter().flat_map(|g| &g.actions)).find(|a| a.index == 0);
        assert!(
            key.is_some_and(|a| matches!(a.full.kind, ActionKind::Key { .. })),
            "{:?}",
            zb.groups
        );
    }

    #[test]
    fn a_refused_edit_says_where() {
        let p = profile();
        let said = locate("stack 1, action 1: boom", &p, &bindings());
        assert!(said.ends_with(": boom"), "{said}");
        assert_eq!(said.matches(" › ").count(), 2, "{said}");
        assert!(!said.contains("stack 1"), "{said}");
        // Anything else stays as it is.
        assert_eq!(locate("disk full", &p, &bindings()), "disk full");
        assert_eq!(locate("stack 99: x", &p, &bindings()), "stack 99: x");
        // A broken file's: the input, and its place in the file kept to find it there.
        let at = broken_problem("stack 1, action 1: boom", Some(&p), &bindings());
        assert_eq!(at.place.as_deref(), Some("stack 1, action 1"));
        assert_eq!(at.says, "boom");
        let input = at.input.expect("its input");
        assert!(said.starts_with(&input), "{said} / {input}");
        // Nothing reads: the numbers alone.
        let at = broken_problem("stack 1, action 1: boom", None, &bindings());
        assert!(at.input.is_none() && at.place.is_some());
        let typo = sidestick_core::config::parse_profile("format = 2\n[profile]\nname = = 1\n")
            .unwrap_err();
        let at = broken_problem(&typo.to_string(), None, &bindings());
        assert_eq!(at.line, Some(3), "{at:?}");
        assert!(!at.says.contains('\n'), "{at:?}");
    }

    #[test]
    fn only_the_profiles_devices_are_listed() {
        // No profile: nothing used, nothing listed.
        let v = build(None, &bindings(), Look::default(), &[]);
        assert!(v.devices.is_empty());
        assert_eq!(v.device, None);
        assert_eq!(v.modes.len(), 1);
        assert!(v.stack.is_none());
        // A profile using only the stick: the throttle isn't listed, nor opened when asked for.
        let mut p = profile();
        p.stacks.retain(|s| s.input.device != id(THROTTLE));
        let look = Look {
            device: Some(id(THROTTLE)),
            ..Look::default()
        };
        let v = build(Some(&p), &bindings(), look, &[]);
        let listed: Vec<&str> = v.devices.iter().map(|d| d.label.as_str()).collect();
        assert_eq!(listed, ["WarBRD"]);
        assert_eq!(v.device, Some(id(STICK)));
    }

    /// The stick's X and Y, each a normal curve then the "Precision" preset linked to a shared condition; Y's normal
    /// curve after it, so Y's precision curve is alone (A7). The throttle's Y uses the preset with no condition.
    #[test]
    fn a_linked_curve_shows_its_shared_condition_and_an_alone_one_says_so() {
        let text = format!(
            r#"
format = 1
[profile]
name = "Test"
next_id = 6

[[shared_condition]]
id = "c5"
preset = "Precision"
when_any = [{{ device = "{STICK}", button = 2 }}, {{ device = "{STICK}", button = 3 }}]

[[stack]]
from = {{ device = "{STICK}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
preset = "Precision"
shared_condition = "c5"

[[stack]]
from = {{ device = "{STICK}", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}
preset = "Precision"
shared_condition = "c5"
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}

[[stack]]
from = {{ device = "{THROTTLE}", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 2, axis = "y" }}
preset = "Precision"
"#
        );
        let p = parse_profile(&text).unwrap();
        let line = |device: &str, axis: Axis, action: usize| {
            let v = build(
                Some(&p),
                &bindings(),
                look(0, device, Control::Axis(axis)),
                &[],
            );
            let block = v.stack.unwrap().blocks.remove(0);
            (block.groups.iter().flat_map(|g| &g.actions))
                .find(|a| a.index == action)
                .unwrap()
                .shared
        };
        let linked = |alone| {
            Some(SharedLine {
                linked: true,
                uses: 2,
                alone,
            })
        };
        assert_eq!(line(STICK, Axis::X, 0), None);
        assert_eq!(line(STICK, Axis::X, 1), linked(false));
        assert_eq!(line(STICK, Axis::Y, 0), linked(true));
        // Uses the preset, no condition: "Same as the other 2 axes" offered.
        let offer = Some(SharedLine {
            linked: false,
            uses: 2,
            alone: false,
        });
        assert_eq!(line(THROTTLE, Axis::Y, 0), offer);
    }
}

/// An add-on's tab and lines: every add-on in the folder gets a tab, its inputs in its list's order then the profile's
/// own names; each name checked against its list, a game with no add-on not checked.
#[cfg(test)]
mod addon_tests {
    use super::*;
    use sidestick_core::bindings::{Binding, Fingerprint};
    use sidestick_core::input::InputRef;

    fn seed() -> AddonSeed {
        let mut seed = GameInputs::new("star-citizen");
        seed.value("fuel");
        seed.value("hull");
        seed.state("gear", "retracted");
        seed.state("gear", "deployed");
        AddonSeed {
            seed,
            game: "Star Citizen".into(),
            short: "SC".into(),
            names: [("gear".to_string(), "Landing gear".to_string())].into(),
            plain: Default::default(),
            states_only: Default::default(),
        }
    }

    /// What a game lights is named by its add-on's short name, or the user's for it; with no add-on here, as the file names it. Never by a
    /// hidden ID.
    #[test]
    fn a_games_light_says_which_game() {
        let deck = "4531abf6-5e12-4663-b9c2-cfbfd94657c1";
        let text = format!(
            "format = 2\n[profile]\nname = \"t\"\n[[device]]\nid = \"{deck}\"\n[[game]]\nname = \"star-citizen\"\n\
             [[stack]]\nfrom = {{ game = \"star-citizen\", state = \"gear\", is = \"deployed\" }}\n[[stack.action]]\n\
             to = {{ device = \"{deck}\", led = \"key:9:ring\", color = \"red\" }}\n"
        );
        let p = sidestick_core::config::parse_profile(&text).unwrap();
        let named = |bindings: &Bindings, addons: &[AddonSeed]| {
            let here = sidestick_core::stack_edit::ThisPc::default();
            let view = build(
                Some(&p),
                bindings,
                Look::default(),
                &[],
                addons,
                &Default::default(),
                &here,
            );
            let Some(Driver::Input { device, .. }) = view.screens.lit.first().map(|l| &l.from)
            else {
                panic!("its light")
            };
            device.clone()
        };
        let mut a = seed();
        a.seed.device = p.games[0].device;
        let mut bindings = Bindings::default();
        bindings.devices.push(Binding {
            id: DeviceId(deck.parse().unwrap()),
            label: "Loupedeck Live".into(),
            fingerprint: Fingerprint {
                vid: sidestick_core::brand::LOUPEDECK_VID,
                pid: sidestick_core::brand::LOUPEDECK_LIVE_PID,
                name: "Loupedeck Live".into(),
                serial: None,
                interface: None,
                path: None,
                axes: Vec::new(),
                buttons: 38,
                hats: 0,
            },
            leds: Default::default(),
            led_layout: Default::default(),
            led_groups: Vec::new(),
            group_colors: Default::default(),
            next_group: 1,
            no_leds: false,
            calibration: Default::default(),
            not_used: false,
            buzz: false,
            color: None,
            pick: None,
        });
        assert_eq!(named(&bindings, std::slice::from_ref(&a)), "SC");
        assert_eq!(named(&bindings, &[]), "star-citizen");
        bindings
            .addon_labels
            .insert("star-citizen".into(), "The 'verse".into());
        assert_eq!(named(&bindings, std::slice::from_ref(&a)), "The 'verse");
    }

    /// A name of the user's with words: its values in the form's order, not their numbers' (a word added in the middle
    /// is numbered last): a cycle following it deals them in that order (step 5's editor).
    #[test]
    fn a_name_of_the_users_values_in_the_forms_order() {
        use sidestick_core::game::typed::{TypedKind, TypedName, TypedValue};
        let words = |w: &[&str]| {
            TypedKind::Values(
                (w.iter().zip(0..))
                    .map(|(is, at)| TypedValue {
                        at: f64::from(at),
                        is: (*is).into(),
                    })
                    .collect(),
            )
        };
        let mut g = GameInputs::new("msfs");
        g.add_typed(
            &TypedName::new("L:LEVER", None, words(&["Up", "Down"])),
            true,
        );
        // Off added between them later: numbered third.
        let now = TypedName::new("L:LEVER", None, words(&["Up", "Off", "Down"]));
        g.rename_typed("L:LEVER", &now, &[], |_| false).unwrap();
        let lines = game_lines(&[g], &[]);
        let order: Vec<&str> = (lines.iter())
            .filter_map(|l| match &l.name {
                GameName::State { is, .. } => Some(is.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["Up", "Off", "Down"]);
        let numbers: Vec<InputRef> = lines.iter().map(|l| l.input).collect();
        assert_ne!(
            numbers[1].control,
            Control::Button(2),
            "Off kept its own number"
        );
    }

    #[test]
    /// A state its list marks `game_states_only` is left out of the tab, back once a stack reads it; the
    /// add-on's names travel with the lines ("Landing gear").
    fn a_game_states_only_state_is_left_out_until_read() {
        let mut a = seed();
        a.states_only.insert("gear".into());
        let sc = a.seed.device;
        let mut p = Profile {
            games: vec![a.seed.clone()],
            device_list: vec![added(sc)],
            ..Profile::default()
        };
        let look = Look {
            device: Some(sc),
            ..Look::default()
        };
        let controls = |p: &Profile| -> Vec<Control> {
            let view = build(
                Some(p),
                &Bindings::default(),
                look,
                &[],
                std::slice::from_ref(&a),
                &Default::default(),
                &Default::default(),
            );
            view.inputs.iter().map(|i| i.control).collect()
        };
        assert_eq!(
            controls(&p),
            [Control::Value(1), Control::Value(2)],
            "the gear left out"
        );
        let gear = InputRef {
            device: sc,
            control: Control::Button(2),
        };
        p.stacks.push(sidestick_core::profile::Stack {
            input: gear,
            mode: sidestick_core::profile::ModeId::DEFAULT,
            actions: Vec::new(),
            when: Default::default(),
        });
        assert_eq!(
            controls(&p),
            [Control::Value(1), Control::Value(2), Control::Button(2)],
            "read by a stack: back"
        );
        let view = build(
            Some(&p),
            &Bindings::default(),
            look,
            &[],
            std::slice::from_ref(&a),
            &Default::default(),
            &Default::default(),
        );
        let label = (view.games.iter())
            .find(|g| g.input == gear)
            .and_then(|g| g.label.as_deref());
        assert_eq!(label, Some("Landing gear"));
    }

    #[test]
    fn an_add_ons_tab_lists_its_names_checked_against_its_list() {
        let a = seed();
        let sc = a.seed.device;
        let mut p = Profile::default();
        // As the seeded parse reads a profile that names "hul" (a typo): the list first, the typo after.
        let mut read = a.seed.clone();
        read.value("hul");
        let mut elite = GameInputs::new("elite");
        elite.value("shields");
        p.games = vec![read, elite.clone()];
        p.device_list.push(added(sc));
        let look = Look {
            device: Some(sc),
            ..Look::default()
        };
        let view = build(
            Some(&p),
            &Bindings::default(),
            look,
            &[],
            &[a],
            &Default::default(),
            &Default::default(),
        );
        let tabs: Vec<(DeviceId, Option<&str>)> = (view.devices.iter())
            .map(|d| (d.id, d.addon.as_deref()))
            .collect();
        assert_eq!(
            tabs,
            [(sc, Some("Star Citizen")), (elite.device, Some("elite"))],
            "the folder's first, then a game with no add-on here (by its signature)"
        );
        assert_eq!(view.device, Some(sc));
        let controls: Vec<Control> = view.inputs.iter().map(|i| i.control).collect();
        assert_eq!(
            controls,
            [
                Control::Value(1),
                Control::Value(2),
                Control::Value(3),
                Control::Button(1),
                Control::Button(2),
            ],
            "values then states"
        );
        let check = |device: DeviceId, control: Control| {
            let at = InputRef { device, control };
            view.games.iter().find(|g| g.input == at).map(|g| g.check)
        };
        assert_eq!(check(sc, Control::Value(2)), Some(NameCheck::There));
        assert_eq!(
            check(sc, Control::Value(3)),
            Some(NameCheck::Missing),
            "hul"
        );
        assert_eq!(check(sc, Control::Button(2)), Some(NameCheck::There));
        assert_eq!(
            check(elite.device, Control::Value(1)),
            Some(NameCheck::NotChecked)
        );
        assert_eq!(
            view.devices[0].stacked,
            [Control::Button(1), Control::Button(2)]
        );
        // Elite is kept for its name only: it isn't in the profile.
        assert!(view.in_profile().map(|d| d.id).eq([sc]));
    }

    /// As its card's ⊕ adds it.
    fn added(id: DeviceId) -> sidestick_core::profile::ProfileDevice {
        sidestick_core::profile::ProfileDevice {
            id,
            optional: false,
            mapped_by_hand: false,
        }
    }

    /// An add-on on this PC but not in the profile (P22): no tab, no "Game states", not opened.
    #[test]
    fn an_add_on_out_of_the_profile_has_no_tab() {
        let a = seed();
        let sc = a.seed.device;
        let look = Look {
            device: Some(sc),
            ..Look::default()
        };
        let mut p = Profile::default();
        let view = |p: &Profile| {
            build(
                Some(p),
                &Bindings::default(),
                look,
                &[],
                std::slice::from_ref(&a),
                &Default::default(),
                &Default::default(),
            )
        };
        let out = view(&p);
        assert_eq!((out.in_profile().count(), out.device), (0, None));
        assert!(!out.game_states_shown());
        p.device_list.push(added(sc));
        let in_it = view(&p);
        assert!(in_it.in_profile().map(|d| d.id).eq([sc]));
        assert_eq!(in_it.device, Some(sc));
        assert!(in_it.game_states_shown());
    }
}
