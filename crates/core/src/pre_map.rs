//! The pre-map (DESIGN.md "Pre-map"): each device of the profile on a vJoy device, then "Do it". A new device gets
//! the basic remap ([`crate::passthrough`]); a mapped device moved to another vJoy device is **retargeted**, never
//! remapped: its stacks stay, only where its outputs land changes. The GUI words everything: what comes back is typed.
//!
//! Engine choices: a device's vJoy device is the one most of its own stacks' outputs go to (the lowest on a tie); the
//! proposal puts a device that fits nowhere on the vJoy device with the most room, so its line shows red; the room is
//! worked out by doing it on a copy ([`apply`]), so what the dialog shows is exactly what Do it makes.

use std::collections::{BTreeMap, BTreeSet};

use crate::calibration::Rests;
use crate::input::{Axis, Control, DeviceId};
use crate::macros::Target;
use crate::output::{Output, VJoyAxis, VJoyButton, VJoyHat, VJoyId};
use crate::passthrough::{Layout, Source, Used, map_inputs, pick};
use crate::profile::{ActionKind, AxisTarget, Profile, ProfileDevice};
use crate::saturation::Saturation;
use crate::trim::Trim;

/// One device of the profile in the pre-map's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub device: DeviceId,
    pub layout: Layout,
    /// Where its axes rest, by its calibration: each new mapping's Range. The caller's to fill.
    pub rests: Rests,
    /// The vJoy device its outputs go to now; None: nothing of it on vJoy.
    pub from: Option<VJoyId>,
    /// New to the profile, nothing mapped (DESIGN.md "Pre-map", 1): what lights the button.
    pub new: bool,
    /// "Ignore" ticked before: it stays unassigned, not new.
    pub by_hand: bool,
    /// Not plugged in now: planned from its last known inputs.
    pub offline: bool,
}

/// The list, for the profile's devices that are here (`devices`: each with its layout), in that order.
pub fn lines(profile: &Profile, devices: &[(DeviceId, Layout)]) -> Vec<Line> {
    (devices.iter())
        .map(|(device, layout)| {
            let by_hand = (profile.device_list.iter()).any(|d| d.id == *device && d.mapped_by_hand);
            let stacked = profile.stacks.iter().any(|s| s.input.device == *device);
            let used = !profile.made_from(*device).is_empty();
            Line {
                device: *device,
                layout: layout.clone(),
                rests: Rests::new(),
                from: home(profile, *device),
                new: !stacked && !used && !by_hand,
                by_hand,
                offline: false,
            }
        })
        .collect()
}

/// Whether the Pre-map button is lit: a device of the profile is new.
pub fn wanted(lines: &[Line]) -> bool {
    lines.iter().any(|l| l.new)
}

/// The vJoy device most of `device`'s own stacks' outputs go to (the lowest on a tie).
fn home(profile: &Profile, device: DeviceId) -> Option<VJoyId> {
    let mut count: BTreeMap<VJoyId, usize> = BTreeMap::new();
    for kind in (profile.stacks.iter())
        .filter(|s| s.input.device == device)
        .flat_map(|s| &s.actions)
        .map(|a| &a.kind)
    {
        if let Some(out) = output_of(kind) {
            *count.entry(vjoy_of(out)).or_default() += 1;
        }
    }
    let most = count.values().copied().max()?;
    count.into_iter().find(|&(_, n)| n == most).map(|(v, _)| v)
}

/// The proposal, one choice per line (None: Not now, or nowhere to go): a mapped device stays where it is, a
/// device marked "Ignore" stays unassigned, the new ones are placed **biggest first (most axes, then buttons), each on the first vJoy device
/// where all its inputs fit** beside what's there (never split); one that fits nowhere goes where there's the most
/// room, its line red.
pub fn propose(
    profile: &Profile,
    lines: &[Line],
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> Vec<Option<VJoyId>> {
    propose_avoiding(profile, lines, vjoy, &BTreeSet::new())
}

/// [`propose`], no new device placed on the vJoy devices in `avoid` (left alone by the user, DESIGN.md "vJoy
/// control", 7); a device already mapped there stays.
pub fn propose_avoiding(
    profile: &Profile,
    lines: &[Line],
    vjoy: &BTreeMap<VJoyId, Layout>,
    avoid: &BTreeSet<VJoyId>,
) -> Vec<Option<VJoyId>> {
    let used = used(profile);
    let mut free: BTreeMap<VJoyId, [usize; 3]> = (vjoy.iter())
        .filter(|(id, _)| !avoid.contains(id))
        .map(|(id, room)| {
            let u = used.get(id).cloned().unwrap_or_default();
            let axes = room.axes.iter().filter(|a| !u.axes.contains(a)).count();
            let buttons = (1..=room.buttons)
                .filter(|b| !u.buttons.contains(b))
                .count();
            let hats = (1..=room.hats).filter(|h| !u.hats.contains(h)).count();
            (*id, [axes, buttons, hats])
        })
        .collect();
    let mut choices: Vec<Option<VJoyId>> = lines.iter().map(|l| l.from).collect();
    let mut new: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].new).collect();
    // Biggest first; the sort is stable, so equals keep the list's order.
    new.sort_by_key(|&i| std::cmp::Reverse(size(&lines[i].layout)));
    for i in new {
        let need = need(&lines[i].layout);
        let fits = |f: &[usize; 3]| (0..3).all(|k| f[k] >= need[k]);
        let roomiest = || {
            (free.iter())
                .max_by_key(|&(id, f)| (f.iter().sum::<usize>(), std::cmp::Reverse(*id)))
                .map(|(id, _)| *id)
        };
        let at = (free.iter())
            .find(|(_, f)| fits(f))
            .map(|(id, _)| *id)
            .or_else(roomiest);
        if let Some(at) = at
            && let Some(f) = free.get_mut(&at)
        {
            for k in 0..3 {
                f[k] = f[k].saturating_sub(need[k]);
            }
        }
        choices[i] = at;
    }
    choices
}

fn need(layout: &Layout) -> [usize; 3] {
    [
        layout.axes.len(),
        usize::from(layout.buttons),
        usize::from(layout.hats),
    ]
}

/// How big a device is, to place the biggest first: its axes first (the scarcest, 8 per vJoy device), then its
/// buttons, then its hats.
fn size(layout: &Layout) -> [usize; 3] {
    need(layout)
}

/// What didn't fit on a vJoy device, by the device whose stack it is (None: a merge's, a macro's): each output once, however
/// many actions drive it (curves, a saturation, its stack in another mode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Short {
    pub device: Option<DeviceId>,
    pub vjoy: VJoyId,
    pub axes: usize,
    pub buttons: usize,
    pub hats: usize,
}

/// A vJoy device's room after the pre-map: used of how many ("axes 6/8, buttons 40/128"). What doesn't fit there counts ("axes
/// 9/8"), each output once whoever drives it, and no more on the vJoy device it leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Room {
    pub axes: (usize, usize),
    pub buttons: (usize, usize),
    pub hats: (usize, usize),
}

/// What [`apply`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct PreMapped {
    pub profile: Profile,
    /// Empty when everything fits: Do it is lit only then.
    pub short: Vec<Short>,
    /// Every vJoy device set up on this PC.
    pub room: BTreeMap<VJoyId, Room>,
    /// The mapped devices that moved: their games' bindings must be redone (R6), unless their vJoy device is in
    /// `swaps`.
    pub moved: Vec<DeviceId>,
    /// vJoy devices trading places whole, in a closed ring (two: a swap), every output keeping its number ([`rings`]):
    /// each to where it goes. The game sees each device where the other was, no rebinding (a swap is how a game's mix-up
    /// gets fixed).
    pub swaps: BTreeMap<VJoyId, VJoyId>,
    /// Devices of the profile not in the list (not plugged in) that move with their whole vJoy device (DESIGN.md
    /// "Pre-map", 5: "offline, moves too"): each with its vJoy device before and after.
    pub offline: Vec<(DeviceId, VJoyId, VJoyId)>,
    /// vJoy devices with outputs on inputs they don't have (an axis, a button or a hat past their size): mapped
    /// before, the vJoy device made smaller since (vJoy 1 set to 4 axes under 8 mapped ones).
    /// What nothing above counts as short, since nothing moves. A vJoy device gone from this PC under what's mapped on it
    /// is here too, everything on it counted.
    pub over: Vec<VJoyId>,
}

/// How many outputs on each vJoy device it doesn't have (an axis it lacks, a button or a hat past its count).
/// A vJoy device that no longer exists counts everything on it (a vJoy 2 gone after a vJoy update once read "Nothing to
/// do"; DESIGN.md "vJoy control", 1).
pub fn over_count(profile: &Profile, vjoy: &BTreeMap<VJoyId, Layout>) -> BTreeMap<VJoyId, usize> {
    past_size(&used(profile), vjoy)
}

fn past_size(
    used: &BTreeMap<VJoyId, Used>,
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> BTreeMap<VJoyId, usize> {
    (used.iter())
        .filter_map(|(&id, u)| {
            let Some(room) = vjoy.get(&id) else {
                return Some((id, u.axes.len() + u.buttons.len() + u.hats.len()))
                    .filter(|(_, n)| *n > 0);
            };
            let axes = u.axes.iter().filter(|a| !room.axes.contains(a)).count();
            let buttons = u.buttons.iter().filter(|&&b| b > room.buttons).count();
            let hats = u.hats.iter().filter(|&&h| h > room.hats).count();
            Some((id, axes + buttons + hats)).filter(|(_, n)| *n > 0)
        })
        .collect()
}

/// Do it, on a copy (the dialog shows its room and its red lines from the same call):
/// - a mapped device moved is retargeted (point 5): **outputs follow the vJoy device they pointed at**. When every
///   device of a vJoy device goes to the same other one, everything aimed at it follows, whoever's stack (or macro,
///   or merge) it is: a swap is a swap. When only some go (a shared vJoy device), only their own outputs follow. A
///   clash where they land: the axis keeps its name if free, else the next free one; a button or hat its number,
///   else the lowest free one. What doesn't fit stays where it was and is counted short.
/// - a device with nothing on vJoy given a vJoy device gets the basic remap there, for the inputs nothing uses yet
///   (point 4); "Ignore" (None) marks it mapped by hand.
pub fn apply(
    profile: &Profile,
    lines: &[Line],
    choices: &[Option<VJoyId>],
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> PreMapped {
    let mut p = profile.clone();
    let mut short: Vec<Short> = Vec::new();
    let chosen = |i: usize| choices.get(i).copied().flatten();

    // Retarget: the vJoy devices moving whole, then each moving device's own.
    let moving: BTreeMap<DeviceId, (VJoyId, VJoyId)> = (lines.iter().enumerate())
        .filter_map(|(i, l)| Some((l.device, (l.from?, chosen(i)?))))
        .filter(|(_, (a, b))| a != b)
        .collect();
    let mut whole: BTreeMap<VJoyId, VJoyId> = BTreeMap::new();
    for from in lines.iter().filter_map(|l| l.from).collect::<BTreeSet<_>>() {
        let to: BTreeSet<Option<VJoyId>> = (lines.iter().enumerate())
            .filter(|(_, l)| l.from == Some(from))
            .map(|(i, _)| chosen(i))
            .collect();
        if let [Some(to)] = to.into_iter().collect::<Vec<_>>()[..]
            && to != from
        {
            whole.insert(from, to);
        }
    }
    let goes = |device: Option<DeviceId>, at: VJoyId| {
        whole.get(&at).copied().or_else(|| {
            device
                .and_then(|d| moving.get(&d))
                .filter(|(a, _)| *a == at)
                .map(|(_, b)| *b)
        })
    };
    // What stays holds its place; then what moves takes its own, or the next free one.
    let mut taken: BTreeMap<VJoyId, Used> = BTreeMap::new();
    visit(&mut p, |device, out| {
        if goes(device, vjoy_of(out)).is_none() {
            take(&mut taken, out);
        }
        out
    });
    let mut landed: BTreeMap<(Output, VJoyId), Option<Output>> = BTreeMap::new();
    let mut counted: BTreeSet<(Option<DeviceId>, Output, VJoyId)> = BTreeSet::new();
    visit(&mut p, |device, out| {
        let Some(to) = goes(device, vjoy_of(out)) else {
            return out;
        };
        let new = *landed
            .entry((out, to))
            .or_insert_with(|| land(out, to, vjoy.get(&to), &mut taken));
        new.unwrap_or_else(|| {
            if counted.insert((device, out, to)) {
                count_short(&mut short, device, to, out);
            }
            out
        })
    });
    // What each vJoy device lacks for what goes there.
    let mut lacks: BTreeMap<VJoyId, [usize; 3]> = BTreeMap::new();
    for ((out, to), _) in landed.iter().filter(|(_, new)| new.is_none()) {
        let kind = match out {
            Output::VJoyAxis(_) => 0,
            Output::VJoyButton(_) => 1,
            Output::VJoyHat(_) => 2,
        };
        lacks.entry(*to).or_default()[kind] += 1;
    }

    // The new ones: the basic remap where they go, beside everything above, biggest first as proposed (the biggest
    // keeps its axis names, a rudder beside it moves to free ones). What doesn't fit where it goes holds no place where it
    // was: it's on its way out, and nothing is done until it fits.
    let mut used = taken;
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(size(&lines[i].layout)));
    for i in order {
        let line = &lines[i];
        if line.from.is_some() {
            continue;
        }
        match chosen(i) {
            None if line.new || line.by_hand => mark_by_hand(&mut p, line.device, true),
            None => {}
            Some(to) => {
                mark_by_hand(&mut p, line.device, false);
                let Some(room) = vjoy.get(&to) else {
                    let [axes, buttons, hats] = need(&line.layout);
                    short.push(Short {
                        device: Some(line.device),
                        vjoy: to,
                        axes,
                        buttons,
                        hats,
                    });
                    continue;
                };
                let skip: BTreeSet<Control> = (p.stacks.iter())
                    .filter(|s| s.input.device == line.device)
                    .map(|s| s.input.control)
                    .collect();
                let source = Source {
                    device: line.device,
                    label: String::new(),
                    layout: line.layout.clone(),
                    rests: line.rests.clone(),
                    target: to,
                };
                let mut stacks = Vec::new();
                let missing = map_inputs(
                    &source,
                    room,
                    used.entry(to).or_default(),
                    &skip,
                    &mut stacks,
                );
                p.stacks.extend(stacks);
                let (axes, buttons, hats) = (missing.axes.len(), missing.buttons.0, missing.hats.0);
                if axes + buttons + hats > 0 {
                    let lack = lacks.entry(to).or_default();
                    for (k, n) in [axes, buttons, hats].into_iter().enumerate() {
                        lack[k] += n;
                    }
                    short.push(Short {
                        device: Some(line.device),
                        vjoy: to,
                        axes,
                        buttons,
                        hats,
                    });
                }
            }
        }
    }

    // Offline devices of the profile: they follow their whole vJoy device (worked out on the profile before).
    let listed: BTreeSet<DeviceId> = lines.iter().map(|l| l.device).collect();
    let offline = (profile.members().into_iter())
        .filter(|d| !listed.contains(d))
        .filter_map(|d| {
            let from = home(profile, d)?;
            whole.get(&from).map(|&to| (d, from, to))
        })
        .collect();

    let room = (vjoy.iter())
        .map(|(id, layout)| {
            let u = used.get(id).cloned().unwrap_or_default();
            let [axes, buttons, hats] = lacks.get(id).copied().unwrap_or_default();
            let room = Room {
                axes: (u.axes.len() + axes, layout.axes.len()),
                buttons: (u.buttons.len() + buttons, usize::from(layout.buttons)),
                hats: (u.hats.len() + hats, usize::from(layout.hats)),
            };
            (*id, room)
        })
        .collect();
    let over = past_size(&used, vjoy).into_keys().collect();
    // Where something landed under another number (a clash, a smaller vJoy device): no swap there.
    let renumbered: BTreeSet<VJoyId> = (landed.iter())
        .filter(|((out, _), new)| new.is_some_and(|n| !same_number(*out, n)))
        .map(|((_, to), _)| *to)
        .collect();
    let swaps = rings(&whole, &moving, &short, &renumbered);
    PreMapped {
        profile: p,
        short,
        room,
        moved: moving.into_keys().collect(),
        swaps,
        offline,
        over,
    }
}

/// The vJoy devices of `whole` in a closed ring (1 → 2 → 1, or 1 → 2 → 3 → 1) where no other mapped device lands:
/// none moving onto a member from elsewhere, nothing short there, nothing renumbered there (a smaller vJoy device).
/// Its outputs then all keep their numbers. A new device may land beside: it maps after, on what's free.
fn rings(
    whole: &BTreeMap<VJoyId, VJoyId>,
    moving: &BTreeMap<DeviceId, (VJoyId, VJoyId)>,
    short: &[Short],
    renumbered: &BTreeSet<VJoyId>,
) -> BTreeMap<VJoyId, VJoyId> {
    let clean = |from: VJoyId, to: VJoyId| {
        moving.values().all(|&(a, b)| b != to || a == from)
            && short.iter().all(|s| s.vjoy != to)
            && !renumbered.contains(&to)
    };
    let mut out = BTreeMap::new();
    for &start in whole.keys() {
        let mut ring = vec![start];
        let mut at = start;
        let closed = loop {
            let Some(&next) = whole.get(&at) else {
                break false;
            };
            if !clean(at, next) {
                break false;
            }
            if next == start {
                break true;
            }
            if ring.contains(&next) || ring.len() > whole.len() {
                break false;
            }
            ring.push(next);
            at = next;
        };
        if closed {
            out.insert(start, whole[&start]);
        }
    }
    out
}

/// "Ignore" kept in the profile (`mapped_by_hand = true` on its `[[device]]`), or taken back.
fn mark_by_hand(p: &mut Profile, device: DeviceId, by_hand: bool) {
    match p.device_list.iter_mut().find(|d| d.id == device) {
        Some(d) => d.mapped_by_hand = by_hand,
        None if by_hand => p.device_list.push(ProfileDevice {
            id: device,
            optional: false,
            mapped_by_hand: true,
        }),
        None => {}
    }
}

fn count_short(short: &mut Vec<Short>, device: Option<DeviceId>, vjoy: VJoyId, out: Output) {
    let at = match short
        .iter()
        .position(|s| s.device == device && s.vjoy == vjoy)
    {
        Some(at) => at,
        None => {
            short.push(Short {
                device,
                vjoy,
                axes: 0,
                buttons: 0,
                hats: 0,
            });
            short.len() - 1
        }
    };
    match out {
        Output::VJoyAxis(_) => short[at].axes += 1,
        Output::VJoyButton(_) => short[at].buttons += 1,
        Output::VJoyHat(_) => short[at].hats += 1,
    }
}

/// Where `out` lands on vJoy device `to`: its own axis name or number if free there, else the next free one.
fn land(
    out: Output,
    to: VJoyId,
    room: Option<&Layout>,
    taken: &mut BTreeMap<VJoyId, Used>,
) -> Option<Output> {
    let room = room?;
    let used = taken.entry(to).or_default();
    match out {
        Output::VJoyAxis(a) => {
            let free = |x: &Axis| room.axes.contains(x) && !used.axes.contains(x);
            let axis = if free(&a.axis) {
                Some(a.axis)
            } else {
                Axis::ALL.into_iter().find(|x| free(x))
            }?;
            used.axes.insert(axis);
            Some(Output::VJoyAxis(VJoyAxis { device: to, axis }))
        }
        Output::VJoyButton(b) => pick(b.button, room.buttons, &mut used.buttons)
            .map(|button| Output::VJoyButton(VJoyButton { device: to, button })),
        Output::VJoyHat(h) => pick(h.hat, room.hats, &mut used.hats)
            .map(|hat| Output::VJoyHat(VJoyHat { device: to, hat })),
    }
}

fn take(taken: &mut BTreeMap<VJoyId, Used>, out: Output) {
    let used = taken.entry(vjoy_of(out)).or_default();
    match out {
        Output::VJoyAxis(a) => used.axes.insert(a.axis),
        Output::VJoyButton(b) => used.buttons.insert(b.button),
        Output::VJoyHat(h) => used.hats.insert(h.hat),
    };
}

/// Every vJoy output the profile uses, by vJoy device: its stacks' (every mode, disabled ones too) and its macros'.
fn used(profile: &Profile) -> BTreeMap<VJoyId, Used> {
    let mut taken = BTreeMap::new();
    let mut p = profile.clone();
    visit(&mut p, |_, out| {
        take(&mut taken, out);
        out
    });
    taken
}

/// Each vJoy output of the profile in turn, with the device whose stack it's in (None: a macro's), replaced by what
/// `f` gives back.
fn visit(p: &mut Profile, mut f: impl FnMut(Option<DeviceId>, Output) -> Output) {
    for stack in &mut p.stacks {
        let device = Some(stack.input.device);
        for action in &mut stack.actions {
            match &mut action.kind {
                ActionKind::Axis {
                    target: AxisTarget::VJoy(target),
                    ..
                } => {
                    if let Output::VJoyAxis(t) = f(device, Output::VJoyAxis(*target)) {
                        *target = t;
                    }
                }
                // It goes with its curves.
                ActionKind::Saturation(Saturation { target, .. })
                | ActionKind::Trim(Trim { target, .. }) => {
                    if let AxisTarget::VJoy(target) = target
                        && let Output::VJoyAxis(t) = f(device, Output::VJoyAxis(*target))
                    {
                        *target = t;
                    }
                }
                ActionKind::Button { target, .. } => {
                    if let Output::VJoyButton(t) = f(device, Output::VJoyButton(*target)) {
                        *target = t;
                    }
                }
                ActionKind::Hat { target } => {
                    if let Output::VJoyHat(t) = f(device, Output::VJoyHat(*target)) {
                        *target = t;
                    }
                }
                ActionKind::Game { .. } | ActionKind::Axis { .. } => {}
                ActionKind::Switch(_)
                | ActionKind::Zone(_)
                | ActionKind::Key { .. }
                | ActionKind::Mouse { .. }
                | ActionKind::Brightness { .. }
                | ActionKind::SetAxis(_)
                | ActionKind::Screen(_)
                | ActionKind::Led { .. } => {}
                ActionKind::Macro { steps, .. } => steps.edit_targets(|target| {
                    if let Target::VJoy(b) = target
                        && let Output::VJoyButton(t) = f(None, Output::VJoyButton(*b))
                    {
                        *b = t;
                    }
                }),
                // A cycle's rows as a macro's steps.
                ActionKind::Cycle { rows } => {
                    for steps in rows.iter_mut().filter_map(|r| r.steps_mut()) {
                        steps.edit_targets(|target| {
                            if let Target::VJoy(b) = target
                                && let Output::VJoyButton(t) = f(None, Output::VJoyButton(*b))
                            {
                                *b = t;
                            }
                        });
                    }
                }
            }
        }
    }
}

fn output_of(kind: &ActionKind) -> Option<Output> {
    match kind {
        ActionKind::Axis { target, .. } => target.vjoy().map(Output::VJoyAxis),
        ActionKind::Button { target, .. } => Some(Output::VJoyButton(*target)),
        ActionKind::Hat { target } => Some(Output::VJoyHat(*target)),
        _ => None,
    }
}

fn vjoy_of(out: Output) -> VJoyId {
    match out {
        Output::VJoyAxis(a) => a.device,
        Output::VJoyButton(b) => b.device,
        Output::VJoyHat(h) => h.device,
    }
}

/// The same axis, button or hat, whatever the vJoy device.
fn same_number(a: Output, b: Output) -> bool {
    match (a, b) {
        (Output::VJoyAxis(x), Output::VJoyAxis(y)) => x.axis == y.axis,
        (Output::VJoyButton(x), Output::VJoyButton(y)) => x.button == y.button,
        (Output::VJoyHat(x), Output::VJoyHat(y)) => x.hat == y.hat,
        _ => false,
    }
}

#[cfg(test)]
mod tests;

/// What the pre-map is missing (DESIGN.md "vJoy control", point 2: the dialog says exactly what): the full-size vJoy
/// devices to grow or add so every new device fits, and the devices no vJoy device can hold (never split).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Needed {
    /// vJoy devices set up here, made full size (only up), each as it becomes.
    pub grow: Vec<(VJoyId, crate::vjoy_setup::VJoySetup)>,
    pub add: Vec<(VJoyId, crate::vjoy_setup::VJoySetup)>,
    pub too_big: Vec<DeviceId>,
}

/// [`Needed`], from the vJoy devices as set up (`vjoy`, with their button counts), one step at a time until it fits,
/// the proposal worked out again each time: first the vJoy devices set up here made full size (the lowest first), each
/// only when that makes one more device fit, then full-size devices added (the next free number, the button rule). The
/// vJoy devices in `avoid` (left alone, point 7) are neither grown nor proposed.
pub fn needed(
    profile: &Profile,
    lines: &[Line],
    vjoy: &BTreeMap<VJoyId, crate::vjoy_setup::VJoySetup>,
    avoid: &BTreeSet<VJoyId>,
) -> Needed {
    use crate::vjoy_setup::{MAX_BUTTONS, MAX_HATS, full_size, grown, next_free};
    let biggest = [
        Axis::ALL.len(),
        usize::from(MAX_BUTTONS),
        usize::from(MAX_HATS),
    ];
    let too_big: Vec<DeviceId> = (lines.iter())
        .filter(|l| l.new && (0..3).any(|k| need(&l.layout)[k] > biggest[k]))
        .map(|l| l.device)
        .collect();
    // Those left out of the count: they fit nowhere, whatever is added.
    let lines: Vec<Line> = (lines.iter())
        .map(|l| Line {
            new: l.new && !too_big.contains(&l.device),
            ..l.clone()
        })
        .collect();
    let mut setups = vjoy.clone();
    let mut grow = Vec::new();
    let mut add = Vec::new();
    loop {
        let now = misfits(profile, &lines, &setups, avoid);
        if now == 0 {
            break;
        }
        // First the ones set up here, made full size, the lowest first, **only when that makes something fit**: growing
        // one whose axes are full for a device short of axes would change a bound vJoy device for nothing (R6).
        let bigger = (vjoy.keys())
            .filter(|id| !avoid.contains(id))
            .filter_map(|id| {
                let others: Vec<u16> = (setups.iter())
                    .filter(|(i, _)| *i != id)
                    .map(|(_, s)| s.buttons)
                    .collect();
                grown(&setups[id], &others).map(|s| (*id, s))
            })
            .find(|(id, setup)| {
                let mut tried = setups.clone();
                tried.insert(*id, setup.clone());
                misfits(profile, &lines, &tried, avoid) < now
            });
        if let Some((id, setup)) = bigger {
            setups.insert(id, setup.clone());
            grow.push((id, setup));
            continue;
        }
        // A vJoy device gone under what's mapped on it comes back first, under its own number.
        let gone =
            (used(profile).into_keys()).find(|id| !setups.contains_key(id) && !avoid.contains(id));
        let ids: Vec<VJoyId> = setups.keys().copied().collect();
        let taken: Vec<u16> = setups.values().map(|s| s.buttons).collect();
        let (Some(id), Some(setup)) = (gone.or_else(|| next_free(&ids)), full_size(&taken)) else {
            break;
        };
        setups.insert(id, setup.clone());
        add.push((id, setup));
    }
    Needed { grow, add, too_big }
}

/// How many devices of the list don't fit on `setups` as proposed (new ones with nowhere to go, or any short), plus
/// the vJoy devices gone under what's mapped on them.
fn misfits(
    profile: &Profile,
    lines: &[Line],
    setups: &BTreeMap<VJoyId, crate::vjoy_setup::VJoySetup>,
    avoid: &BTreeSet<VJoyId>,
) -> usize {
    let layouts: BTreeMap<VJoyId, Layout> =
        (setups.iter()).map(|(id, s)| (*id, s.layout())).collect();
    let choices = propose_avoiding(profile, lines, &layouts, avoid);
    let done = apply(profile, lines, &choices, &layouts);
    (lines.iter().zip(&choices))
        .filter(|(l, c)| {
            (l.new && c.is_none()) || done.short.iter().any(|s| s.device == Some(l.device))
        })
        .count()
        + (done.over.iter())
            .filter(|id| !layouts.contains_key(id))
            .count()
}
