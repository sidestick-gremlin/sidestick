//! The LED canvas's edits (DESIGN.md "The LED canvas", points 3 to 5 and 13). Where an LED sits and its name
//! are the device's (the bindings, the same in every profile). Groups are the device's too, shared by every profile,
//! unless a profile has its own copy of that device's groups: all or nothing per device. A
//! profile without a copy gets the device's groups slipped in at load ([`mount_groups`], in memory only), so the
//! engine finds every group in the profile, by device and ID.
//!
//! Each call is one change; the controller saves it (the bindings or the profile) and keeps it for Ctrl+Z.

use std::collections::BTreeMap;
use std::fmt;

use crate::bindings::{Binding, Bindings, LedPlace};
use crate::input::DeviceId;
use crate::led::{DeviceLed, LedId, LedState};
use crate::profile::{ActionKind, ItemId, LedGroup, LedLine, LedTarget, ModeId, ModeLed, Profile};

/// Why a layout edit couldn't be made. On an error, nothing changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    NoSuchGroup,
    /// A group name empty, or another group's on that device (case aside).
    BadName,
    /// A group needs at least one LED.
    NoLeds,
    /// Two LEDs on one spot of the grid.
    Taken,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchGroup => "no such LED group",
            Self::BadName => "an LED group needs a name of its own",
            Self::NoLeds => "a group needs at least one LED",
            Self::Taken => "two LEDs can't sit on the same spot",
        })
    }
}

/// A mode's color on one LED ([`Profile::mode_colors`]): what it shows, the mode it comes from, the group it's set
/// through (None: its own).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Painted<'a> {
    pub show: &'a LedState,
    pub mode: ModeId,
    pub via: Option<ItemId>,
}

/// What uses a group (G8's question): the LED actions on it, the modes painting it, in how many profiles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GroupUses {
    pub actions: usize,
    pub modes: usize,
    pub profiles: usize,
}

impl GroupUses {
    pub fn any(&self) -> bool {
        self.actions + self.modes > 0
    }

    pub fn add(&mut self, other: GroupUses) {
        self.actions += other.actions;
        self.modes += other.modes;
        self.profiles += usize::from(other.any());
    }
}

// ---- One device's groups, wherever they live (the bindings or a profile's copy) ----

fn name_free(groups: &[LedGroup], device: DeviceId, name: &str, except: Option<ItemId>) -> bool {
    let others = (groups.iter())
        .filter(|g| g.device == device && Some(g.id) != except)
        .map(|g| g.name.as_str());
    crate::name_free(name, others)
}

/// `base`, or `base 2`, … : the first free group name on the device.
fn free_name(groups: &[LedGroup], device: DeviceId, base: &str) -> String {
    (1..)
        .map(|n| match n {
            1 => base.trim().to_string(),
            n => format!("{} {n}", base.trim()),
        })
        .find(|name| name_free(groups, device, name, None))
        .unwrap_or_default()
}

/// These LEDs leave their groups; a group left empty goes unless `used` says something uses it.
fn leave(
    groups: &mut Vec<LedGroup>,
    device: DeviceId,
    leds: &[LedId],
    used: impl Fn(ItemId) -> bool,
) {
    for g in groups.iter_mut().filter(|g| g.device == device) {
        g.leds.retain(|l| !leds.contains(l));
    }
    groups.retain(|g| g.device != device || !g.leds.is_empty() || used(g.id));
}

/// "Group": a new group of these LEDs (they leave their old ones), named `name` or `name 2`…
fn make(
    groups: &mut Vec<LedGroup>,
    device: DeviceId,
    leds: &[LedId],
    name: &str,
    used: impl Fn(ItemId) -> bool,
    new_id: impl FnOnce() -> ItemId,
) -> Result<ItemId, LayoutError> {
    if leds.is_empty() {
        return Err(LayoutError::NoLeds);
    }
    if name.trim().is_empty() {
        return Err(LayoutError::BadName);
    }
    leave(groups, device, leds, used);
    let name = free_name(groups, device, name);
    let id = new_id();
    let mut members = leds.to_vec();
    members.sort_unstable();
    members.dedup();
    groups.push(LedGroup {
        id,
        name,
        device,
        leds: members,
        origin: None,
        mounted: false,
    });
    Ok(id)
}

fn rename(
    groups: &mut [LedGroup],
    device: DeviceId,
    id: ItemId,
    name: &str,
) -> Result<(), LayoutError> {
    if !name_free(groups, device, name, Some(id)) {
        return Err(LayoutError::BadName);
    }
    let g = groups
        .iter_mut()
        .find(|g| g.device == device && g.id == id)
        .ok_or(LayoutError::NoSuchGroup)?;
    g.name = name.trim().to_string();
    Ok(())
}

// ---- The device's side: places, names, its own groups ----

impl Binding {
    /// Where an LED sits on the canvas, if placed.
    pub fn led_at(&self, led: LedId) -> Option<(i32, i32)> {
        self.led_layout.get(&led).and_then(|p| p.at)
    }

    /// The name the user gave an LED on the canvas, if any.
    pub fn led_name(&self, led: LedId) -> Option<&str> {
        self.led_layout.get(&led).and_then(|p| p.name.as_deref())
    }

    /// LEDs moved on the canvas (dragged, dropped from "Not placed", or back there with None), all at once: a
    /// selection or a group moves together. Refused when two LEDs would share a spot.
    pub fn place_leds(&mut self, moves: &[(LedId, Option<(i32, i32)>)]) -> Result<(), LayoutError> {
        let mut layout = self.led_layout.clone();
        for &(led, at) in moves {
            layout.entry(led).or_default().at = at;
        }
        let mut spots: Vec<(i32, i32)> = layout.values().filter_map(|p| p.at).collect();
        let before = spots.len();
        spots.sort_unstable();
        spots.dedup();
        if spots.len() != before {
            return Err(LayoutError::Taken);
        }
        layout.retain(|_, p| *p != LedPlace::default());
        self.led_layout = layout;
        Ok(())
    }

    /// An LED's name on the canvas ("Gear"); empty: none (its address shows).
    pub fn name_led(&mut self, led: LedId, name: &str) {
        let name = name.trim();
        self.led_layout.entry(led).or_default().name = (!name.is_empty()).then(|| name.to_string());
        self.led_layout.retain(|_, p| *p != LedPlace::default());
    }

    /// "Group" on the device's groups. `used`: whether a profile uses a group (an emptied one then stays).
    pub fn group_leds(
        &mut self,
        leds: &[LedId],
        name: &str,
        used: impl Fn(ItemId) -> bool,
    ) -> Result<ItemId, LayoutError> {
        let device = self.id;
        let next = &mut self.next_group;
        make(&mut self.led_groups, device, leds, name, used, || {
            let id = ItemId((*next).max(1));
            *next = id.0 + 1;
            id
        })
    }

    pub fn ungroup_leds(&mut self, leds: &[LedId], used: impl Fn(ItemId) -> bool) {
        leave(&mut self.led_groups, self.id, leds, used);
    }

    pub fn rename_group(&mut self, id: ItemId, name: &str) -> Result<(), LayoutError> {
        rename(&mut self.led_groups, self.id, id, name)
    }

    /// The group goes from the device (what uses it in the profiles goes with it: [`Profile::forget_group`]).
    pub fn delete_group(&mut self, id: ItemId) -> Result<(), LayoutError> {
        let before = self.led_groups.len();
        self.led_groups.retain(|g| g.id != id);
        if self.led_groups.len() == before {
            return Err(LayoutError::NoSuchGroup);
        }
        // Its color in the device's own colors goes with it (G8).
        self.group_colors.remove(&id);
        Ok(())
    }
}

impl Bindings {
    /// An LED's name on its device's canvas, if any (the stack shows it).
    pub fn led_name(&self, led: DeviceLed) -> Option<&str> {
        self.get(led.device).and_then(|b| b.led_name(led.led))
    }
}

/// The device's groups slipped into the profile (DESIGN.md "The LED canvas", point 13), for every device whose groups
/// the profile doesn't have its own copy of; the ones mounted before go first. In memory only: never written to the
/// profile. Called at load and whenever the bindings change.
pub fn mount_groups(profile: &mut Profile, bindings: &Bindings) {
    profile.led_groups.retain(|g| !g.mounted);
    for b in &bindings.devices {
        if profile.own_led_groups.contains(&b.id) {
            continue;
        }
        profile
            .led_groups
            .extend(b.led_groups.iter().map(|g| LedGroup {
                mounted: true,
                ..g.clone()
            }));
    }
}

// ---- The profile's side: its copies, and what uses a group ----

impl Profile {
    /// Whether this profile has its own copy of the device's groups.
    pub fn owns_groups(&self, device: DeviceId) -> bool {
        self.own_led_groups.contains(&device)
    }

    /// What uses a group in this profile: its LED actions, the modes painting it.
    pub fn group_uses(&self, device: DeviceId, id: ItemId) -> GroupUses {
        let on = |t: &LedTarget| *t == LedTarget::Group { device, id };
        let actions = self
            .stacks
            .iter()
            .flat_map(|s| &s.actions)
            .filter(|a| a.kind.led_targets().any(|t| on(&t)))
            .count()
            // A condition's light counts as an action (DESIGN.md "A condition's light").
            + (self.stacks.iter().flat_map(crate::profile::Stack::lights))
                .filter(|l| l.iter().flat_map(LedLine::targets).any(on))
                .count();
        let mut modes: Vec<_> = self
            .mode_leds
            .iter()
            .filter(|m| on(&m.target))
            .map(|m| m.mode)
            .collect();
        modes.sort_unstable();
        modes.dedup();
        GroupUses {
            actions,
            modes: modes.len(),
            profiles: 0,
        }
    }

    /// A mode's color on an LED or a group (the LED layer): set (`Some`), or cleared (`None`: the mode says
    /// nothing about it, what's under it shows). One per mode and target.
    pub fn set_mode_led(&mut self, mode: ModeId, target: LedTarget, show: Option<LedState>) {
        self.mode_leds
            .retain(|m| !(m.mode == mode && m.target == target));
        if let Some(show) = show {
            self.mode_leds.push(ModeLed { mode, target, show });
        }
    }

    /// What each LED of `device` shows through the modes `order` (a mode's lens: the first mode that sets it wins, in
    /// a mode its own color before its group's, as the engine paints them), with the mode it comes from and the
    /// group it's set through (None: its own). The live buttons' LEDs aside. For the LED layer, not the engine.
    pub fn led_lens(
        &self,
        device: DeviceId,
        order: &[ModeId],
    ) -> BTreeMap<LedId, (LedState, ModeId, Option<ItemId>)> {
        self.mode_colors(order, Some(device))
            .into_iter()
            .map(|(led, p)| (led.led, (p.show.clone(), p.mode, p.via)))
            .collect()
    }

    /// The one rule for the modes' colors (DESIGN.md "LED control", step 3; G7), for the engine's paint and the LED
    /// layer alike: per LED, the first mode in `order` that sets it, through itself or its group; in a mode its own
    /// color before its group's. `device`: only that device's LEDs (the layer); None: all (the engine).
    pub fn mode_colors(
        &self,
        order: &[ModeId],
        device: Option<DeviceId>,
    ) -> BTreeMap<DeviceLed, Painted<'_>> {
        let mut out: BTreeMap<DeviceLed, Painted<'_>> = BTreeMap::new();
        for &mode in order {
            for group in [false, true] {
                for m in (self.mode_leds.iter()).filter(|m| {
                    m.mode == mode
                        && m.target.is_group() == group
                        && device.is_none_or(|d| m.target.device() == Some(d))
                }) {
                    let via = match m.target {
                        LedTarget::Group { id, .. } => Some(id),
                        LedTarget::Led(_) | LedTarget::All | LedTarget::ThisKey(_) => None,
                    };
                    for led in self.list_leds(std::slice::from_ref(&m.target)) {
                        out.entry(led).or_insert(Painted {
                            show: &m.show,
                            mode,
                            via,
                        });
                    }
                }
            }
        }
        out
    }

    fn used(&self, device: DeviceId) -> impl Fn(ItemId) -> bool + '_ {
        move |id| self.group_uses(device, id).any()
    }

    /// "Group" in this profile's own copy of the device's groups.
    pub fn group_leds(
        &mut self,
        device: DeviceId,
        leds: &[LedId],
        name: &str,
    ) -> Result<ItemId, LayoutError> {
        let mut groups = std::mem::take(&mut self.led_groups);
        let made = {
            let this = &*self;
            let mut next = this.next_id;
            let made = make(&mut groups, device, leds, name, this.used(device), || {
                let id = ItemId(next.max(1));
                next = id.0 + 1;
                id
            });
            made.map(|id| (id, next))
        };
        self.led_groups = groups;
        let (id, next) = made?;
        self.next_id = next;
        Ok(id)
    }

    pub fn ungroup_leds(&mut self, device: DeviceId, leds: &[LedId]) {
        let mut groups = std::mem::take(&mut self.led_groups);
        leave(&mut groups, device, leds, self.used(device));
        self.led_groups = groups;
    }

    pub fn rename_group(
        &mut self,
        device: DeviceId,
        id: ItemId,
        name: &str,
    ) -> Result<(), LayoutError> {
        rename(&mut self.led_groups, device, id, name)
    }

    /// What uses a group goes (the modes' colors on it, the group in its LED actions' lines, a line it leaves with no
    /// target, an action it leaves with no line), and the group if it's this profile's own (G8, G14). Its LEDs keep their own settings. Returns
    /// what used it.
    pub fn forget_group(&mut self, device: DeviceId, id: ItemId) -> GroupUses {
        let uses = self.group_uses(device, id);
        let on = |t: &LedTarget| *t == LedTarget::Group { device, id };
        // A linked action's copy too: a device group's delete also edits the PC's LED presets' files (the caller's,
        // with `LedPreset::forget_group`), so the copy matches at the next load.
        for s in &mut self.stacks {
            s.actions.retain_mut(|a| match &mut a.kind {
                ActionKind::Led { lines, off, .. } => !drop_target(lines, off, on),
                // A screen's light goes, its words stay.
                kind => {
                    if let Some(s) = kind.screen_mut()
                        && drop_target(&mut s.light.lines, &mut s.light.off, on)
                    {
                        s.light = Default::default();
                    }
                    true
                }
            });
            // A light left with no target goes (its preset link too); its condition stays.
            let lists =
                std::iter::once(&mut s.when).chain(s.actions.iter_mut().map(|a| &mut a.when));
            for when in lists {
                if drop_target(&mut when.light, &mut Vec::new(), on) {
                    when.clear_light();
                }
            }
        }
        for shared in &mut self.shared {
            if drop_target(&mut shared.when.light, &mut Vec::new(), on) {
                shared.when.clear_light();
            }
        }
        self.mode_leds.retain(|m| !on(&m.target));
        self.led_groups
            .retain(|g| !(g.device == device && g.id == id));
        uses
    }

    /// Every action and mode color on one of the device's groups moved to another, all in one pass: `map` holds (old
    /// ID, new ID) pairs, and an old ID may be another pair's new one (the device's and the profile's IDs are counted
    /// apart), so nothing is moved twice. A linked action's copy moves too (its preset keeps the device's IDs: mounting
    /// maps them the same way).
    fn retarget(&mut self, device: DeviceId, map: &[(ItemId, ItemId)]) {
        let moved = |t: &LedTarget| match t {
            LedTarget::Group { device: d, id } if *d == device => map
                .iter()
                .find(|(from, _)| from == id)
                .map(|&(_, to)| LedTarget::Group { device, id: to }),
            _ => None,
        };
        // Every list of lines: the LED actions' two and the Screens', the lights (DESIGN.md "A condition's light"), shared ones too.
        let mut lists: Vec<&mut Vec<LedLine>> = Vec::new();
        for s in &mut self.stacks {
            for a in &mut s.actions {
                if let Some((lines, off)) = a.kind.led_lists_mut() {
                    lists.push(lines);
                    lists.push(off);
                }
                lists.push(&mut a.when.light);
            }
            lists.push(&mut s.when.light);
        }
        lists.extend(self.shared.iter_mut().map(|s| &mut s.when.light));
        for list in lists {
            for l in list.iter_mut() {
                if let LedLine::Show { targets, .. } = l {
                    for target in targets {
                        if let Some(new) = moved(target) {
                            *target = new;
                        }
                    }
                }
            }
        }
        for m in &mut self.mode_leds {
            if let Some(new) = moved(&m.target) {
                m.target = new;
            }
        }
    }

    /// "Use this profile's own groups": the device's groups (mounted) become this profile's copy, each with an ID of
    /// the profile's (what uses them follows) and the group it came from.
    pub fn own_groups(&mut self, device: DeviceId) {
        if !self.own_led_groups.insert(device) {
            return;
        }
        let shared: Vec<LedGroup> = self
            .led_groups
            .iter()
            .filter(|g| g.device == device && g.mounted)
            .cloned()
            .collect();
        self.led_groups
            .retain(|g| !(g.device == device && g.mounted));
        let mut map = Vec::new();
        for g in shared {
            let id = self.new_id();
            map.push((g.id, id));
            self.led_groups.push(LedGroup {
                id,
                origin: Some(g.id),
                mounted: false,
                ..g
            });
        }
        self.retarget(device, &map);
    }

    /// Going back to the device's groups would lose these: the copy's groups the device doesn't have (made here, or
    /// deleted on the device since), with what uses them (the question asked first: G8).
    pub fn copy_only_groups(
        &self,
        device: DeviceId,
        shared: &[LedGroup],
    ) -> Vec<(String, GroupUses)> {
        self.led_groups
            .iter()
            .filter(|g| g.device == device && !g.mounted)
            .filter(|g| g.origin.is_none_or(|o| !shared.iter().any(|s| s.id == o)))
            .map(|g| (g.name.clone(), self.group_uses(device, g.id)))
            .collect()
    }

    /// "Use the device's groups": the copy goes; what used a copied group uses the device's again, what used a group
    /// only the copy had goes with it ([`Profile::copy_only_groups`]). `shared`: the device's groups now.
    pub fn drop_own_groups(&mut self, device: DeviceId, shared: &[LedGroup]) {
        if !self.own_led_groups.remove(&device) {
            return;
        }
        let copy: Vec<LedGroup> = self
            .led_groups
            .iter()
            .filter(|g| g.device == device && !g.mounted)
            .cloned()
            .collect();
        let mut map = Vec::new();
        for g in copy {
            match g.origin.filter(|o| shared.iter().any(|s| s.id == *o)) {
                Some(o) => map.push((g.id, o)),
                None => {
                    self.forget_group(device, g.id);
                }
            }
        }
        self.retarget(device, &map);
        self.led_groups.retain(|g| g.device != device);
        self.led_groups.extend(shared.iter().map(|g| LedGroup {
            mounted: true,
            ..g.clone()
        }));
    }
}

/// A group deleted out of an LED action's (or preset's) lists (G14): it leaves each line; a line left with no target
/// goes. True when the lists named it and now name nothing: the action (or preset) goes too.
pub(crate) fn drop_target(
    lines: &mut Vec<LedLine>,
    off: &mut Vec<LedLine>,
    on: impl Fn(&LedTarget) -> bool,
) -> bool {
    let named = (lines.iter().chain(off.iter())).any(|l| l.targets().iter().any(&on));
    for list in [&mut *lines, &mut *off] {
        list.retain_mut(|l| match l {
            LedLine::Show { targets, .. } => {
                targets.retain(|t| !on(t));
                !targets.is_empty()
            }
            LedLine::Wait(..) => true,
        });
    }
    named && !(lines.iter().chain(off.iter())).any(|l| !l.targets().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> LedId {
        s.parse().unwrap()
    }

    fn bindings() -> Bindings {
        let mut b = Bindings::default();
        b.add(
            "Throttle".into(),
            crate::bindings::Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: "Throttle".into(),
                serial: None,
                interface: None,
                path: None,
                axes: Vec::new(),
                buttons: 0,
                hats: 0,
            },
        );
        b
    }

    fn paint(p: &mut Profile, device: DeviceId, group: ItemId) {
        p.mode_leds.push(ModeLed {
            mode: crate::profile::ModeId::DEFAULT,
            target: LedTarget::Group { device, id: group },
            show: LedState::Solid(crate::led::Color::rgb(255, 0, 0)),
        });
    }

    #[test]
    fn a_modes_lens_first_mode_wins_its_own_before_its_groups() {
        use crate::led::Color;
        let bs = bindings();
        let device = bs.devices[0].id;
        let mut p = Profile::default();
        let combat = p.add_mode(ModeId::DEFAULT, None, "Combat").unwrap();
        let g = p
            .group_leds(device, &[id("onboard:1"), id("onboard:2")], "Weapons")
            .unwrap();
        let solid = |r, g, b| Some(LedState::Solid(Color::rgb(r, g, b)));
        let led = |s| LedTarget::Led(DeviceLed { device, led: id(s) });
        // Default: Fire (onboard:2) white, onboard:3 green; Combat: group Weapons red, Fire purple.
        p.set_mode_led(ModeId::DEFAULT, led("onboard:2"), solid(255, 255, 255));
        p.set_mode_led(ModeId::DEFAULT, led("onboard:3"), solid(0, 255, 0));
        p.set_mode_led(combat, LedTarget::Group { device, id: g }, solid(255, 0, 0));
        p.set_mode_led(combat, led("onboard:2"), solid(128, 0, 255));
        let lens = p.led_lens(device, &p.lens(combat));
        assert_eq!(
            lens[&id("onboard:1")],
            (solid(255, 0, 0).unwrap(), combat, Some(g))
        );
        assert_eq!(
            lens[&id("onboard:2")],
            (solid(128, 0, 255).unwrap(), combat, None)
        );
        assert_eq!(lens[&id("onboard:3")].1, ModeId::DEFAULT, "from Default");
        // Fire's own color cleared in Combat: Combat's group color shows, not Default's own (Combat comes first).
        p.set_mode_led(combat, led("onboard:2"), None);
        let lens = p.led_lens(device, &p.lens(combat));
        assert_eq!(
            lens[&id("onboard:2")],
            (solid(255, 0, 0).unwrap(), combat, Some(g))
        );
        // Set again replaces, never two for one target.
        p.set_mode_led(combat, LedTarget::Group { device, id: g }, solid(0, 0, 255));
        assert_eq!(p.mode_leds.iter().filter(|m| m.mode == combat).count(), 1);
    }

    #[test]
    fn placing_moves_together_and_refuses_a_shared_spot() {
        let mut b = bindings().devices.remove(0);
        b.place_leds(&[
            (id("onboard:1"), Some((0, 0))),
            (id("onboard:2"), Some((1, 0))),
        ])
        .unwrap();
        // A selection moved one to the right: the first takes the second's old spot, fine.
        b.place_leds(&[
            (id("onboard:1"), Some((1, 0))),
            (id("onboard:2"), Some((2, 0))),
        ])
        .unwrap();
        assert_eq!(b.led_at(id("onboard:1")), Some((1, 0)));
        assert_eq!(
            b.place_leds(&[(id("onboard:1"), Some((2, 0)))]),
            Err(LayoutError::Taken)
        );
        assert_eq!(b.led_at(id("onboard:1")), Some((1, 0)));
        // Back to "Not placed", unnamed: not listed any more.
        b.place_leds(&[(id("onboard:2"), None)]).unwrap();
        assert_eq!(b.led_layout.len(), 1);
    }

    #[test]
    fn a_name_is_kept_off_the_canvas_too() {
        let mut b = bindings().devices.remove(0);
        b.name_led(id("onboard:3"), " Gear ");
        assert_eq!(b.led_name(id("onboard:3")), Some("Gear"));
        assert_eq!(b.led_at(id("onboard:3")), None);
        b.name_led(id("onboard:3"), "");
        assert!(b.led_layout.is_empty());
    }

    #[test]
    fn a_groups_baseline_color_under_its_leds_own_and_gone_with_it() {
        use crate::led::Color;
        let mut bs = bindings();
        let b = &mut bs.devices[0];
        let g = b
            .group_leds(&[id("onboard:1"), id("onboard:2")], "Weapons", |_| false)
            .unwrap();
        let (red, white) = (Color::rgb(255, 0, 0), Color::rgb(255, 255, 255));
        b.group_colors.insert(g, red);
        b.leds.insert(id("onboard:2"), white);
        b.leds.insert(id("onboard:5"), white);
        let base = b.baseline();
        assert_eq!(base.get(&id("onboard:1")), Some(&red));
        assert_eq!(
            base.get(&id("onboard:2")),
            Some(&white),
            "its own beats its group's"
        );
        assert_eq!(base.get(&id("onboard:5")), Some(&white));
        assert_eq!(base.len(), 3);
        b.delete_group(g).unwrap();
        assert!(b.group_colors.is_empty());
        assert_eq!(b.baseline().get(&id("onboard:1")), None);
    }

    #[test]
    fn device_groups_are_mounted_and_one_group_per_led() {
        let mut bs = bindings();
        let device = bs.devices[0].id;
        let b = &mut bs.devices[0];
        let a = b
            .group_leds(&[id("onboard:1"), id("onboard:2")], "Weapons", |_| false)
            .unwrap();
        let again = b
            .group_leds(&[id("onboard:1"), id("onboard:2")], "Weapons", |_| false)
            .unwrap();
        assert_ne!(a, again, "IDs never given twice");
        // The first lost both LEDs, nothing used it: gone; its name was free again.
        assert_eq!(b.led_groups.len(), 1);
        assert_eq!(b.led_groups[0].name, "Weapons");
        let mut p = Profile::default();
        mount_groups(&mut p, &bs);
        assert!(p.led_group(device, again).is_some_and(|g| g.mounted));
        // Mounted again: not twice.
        mount_groups(&mut p, &bs);
        assert_eq!(p.led_groups.len(), 1);
    }

    #[test]
    fn a_profile_copy_keeps_what_uses_the_groups_and_going_back_too() {
        let mut bs = bindings();
        let device = bs.devices[0].id;
        let shared = bs.devices[0]
            .group_leds(&[id("onboard:1")], "Gear", |_| false)
            .unwrap();
        let mut p = Profile::default();
        mount_groups(&mut p, &bs);
        paint(&mut p, device, shared);
        p.own_groups(device);
        let copy = p.led_groups[0].clone();
        assert_eq!((copy.mounted, copy.origin), (false, Some(shared)));
        assert_eq!(p.group_uses(device, copy.id).modes, 1, "the color followed");
        // Mounting leaves a device the profile owns alone.
        mount_groups(&mut p, &bs);
        assert_eq!(p.led_groups.len(), 1);
        // A group of the copy alone: lost when going back (asked first).
        let local = p.group_leds(device, &[id("onboard:5")], "Lights").unwrap();
        paint(&mut p, device, local);
        let lost = p.copy_only_groups(device, &bs.devices[0].led_groups);
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].0, "Lights");
        p.drop_own_groups(device, &bs.devices[0].led_groups);
        assert!(!p.owns_groups(device));
        assert_eq!(p.mode_leds.len(), 1, "Lights' color went with it");
        assert_eq!(
            p.group_uses(device, shared).modes,
            1,
            "Gear's is the device's again"
        );
        assert!(p.led_group(device, shared).is_some_and(|g| g.mounted));
    }

    #[test]
    fn a_used_group_stays_empty_and_forgetting_it_takes_what_uses_it() {
        let device = DeviceId(uuid::Uuid::from_u128(7));
        let mut p = Profile::default();
        p.own_groups(device);
        let g = p.group_leds(device, &[id("onboard:1")], "Gear").unwrap();
        paint(&mut p, device, g);
        p.ungroup_leds(device, &[id("onboard:1")]);
        assert_eq!(p.led_group(device, g).map(|g| g.leds.len()), Some(0));
        let uses = p.forget_group(device, g);
        assert_eq!((uses.actions, uses.modes), (0, 1));
        assert!(p.mode_leds.is_empty());
        assert!(p.led_groups.is_empty());
        assert!(
            !p.stacks
                .iter()
                .flat_map(|s| &s.actions)
                .any(|a| matches!(a.kind, ActionKind::Led { .. }))
        );
    }

    #[test]
    fn forgetting_a_group_takes_it_from_the_lists_and_an_action_left_empty_goes() {
        // G13: button 1's list has the group and an LED, button 2's the group alone.
        let mut p = crate::config::parse_profile(
            r#"format = 1
[profile]
name = "G13"

[[led_group]]
id = "g1"
name = "Weapons"
device = "00000000-0000-0000-0000-000000000007"
leds = ["onboard:1", "onboard:2"]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { targets = [
  { device = "00000000-0000-0000-0000-000000000007", group = "g1" },
  { device = "00000000-0000-0000-0000-000000000007", led = "onboard:5" },
], color = "red" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000007", group = "g1", color = "green" }
"#,
        )
        .unwrap();
        let device = DeviceId(uuid::Uuid::from_u128(7));
        let g = p.led_groups[0].id;
        let uses = p.forget_group(device, g);
        assert_eq!(uses.actions, 2, "the question counts both");
        assert_eq!(
            p.stacks[0].actions[0]
                .kind
                .led_targets()
                .collect::<Vec<_>>(),
            [LedTarget::Led(DeviceLed {
                device,
                led: id("onboard:5")
            })],
            "only the group left the list"
        );
        assert!(p.stacks[1].actions.is_empty(), "its list left empty: gone");
    }

    #[test]
    fn the_mode_colors_rule_is_the_engines_and_the_layers() {
        let device = DeviceId(uuid::Uuid::from_u128(7));
        let other = DeviceId(uuid::Uuid::from_u128(8));
        let mut p = Profile::default();
        p.own_groups(device);
        let g = p
            .group_leds(device, &[id("onboard:1"), id("onboard:2")], "Gear")
            .unwrap();
        let solid = |r, gr, b| Some(LedState::Solid(crate::led::Color::rgb(r, gr, b)));
        p.set_mode_led(
            ModeId::DEFAULT,
            LedTarget::Group { device, id: g },
            solid(255, 0, 0),
        );
        p.set_mode_led(
            ModeId::DEFAULT,
            LedTarget::Led(DeviceLed {
                device,
                led: id("onboard:2"),
            }),
            solid(0, 255, 0),
        );
        p.set_mode_led(
            ModeId::DEFAULT,
            LedTarget::Led(DeviceLed {
                device: other,
                led: id("onboard:1"),
            }),
            solid(0, 0, 255),
        );
        let all = p.mode_colors(&[ModeId::DEFAULT], None);
        assert_eq!(all.len(), 3);
        let lens = p.led_lens(device, &[ModeId::DEFAULT]);
        assert_eq!(lens.len(), 2, "the layer: one device");
        for (led, (show, mode, via)) in &lens {
            let p = all[&DeviceLed { device, led: *led }];
            assert_eq!(
                (p.show, p.mode, p.via),
                (show, *mode, *via),
                "the same rule"
            );
        }
        assert_eq!(
            lens[&id("onboard:2")].2,
            None,
            "its own color beats its group's (G7)"
        );
    }

    #[test]
    fn names_are_unique_per_device() {
        let device = DeviceId(uuid::Uuid::from_u128(7));
        let other = DeviceId(uuid::Uuid::from_u128(8));
        let mut p = Profile::default();
        let a = p.group_leds(device, &[id("onboard:1")], "Gear").unwrap();
        p.group_leds(device, &[id("onboard:2")], "Lights").unwrap();
        // Another device may have a "Gear" of its own.
        assert!(p.group_leds(other, &[id("onboard:1")], "Gear").is_ok());
        assert_eq!(
            p.rename_group(device, a, "lights"),
            Err(LayoutError::BadName)
        );
        p.rename_group(device, a, "Landing").unwrap();
        assert_eq!(p.led_group(device, a).unwrap().name, "Landing");
    }
}
