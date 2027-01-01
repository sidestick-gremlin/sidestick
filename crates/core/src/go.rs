//! Go / no-go for Switch on (DESIGN.md "GUI", use case 1): refuse what can't work, allow with a warning what works
//! partly, never pull the rug mid-game.
//!
//! (a) Blocking, On refused with the reason: the doctor's reds (vJoy missing or disabled, none of the profile's
//! devices reachable…: DESIGN.md "The doctor", point 7), beside the profile's own checks. (b) Only what the active profile uses can block: the rest is a warning at most. (c) A used
//! device missing, a preset missing or a broken condition (C13) blocks by default; the user may still switch on, after a
//! confirmation. (d) An optional device missing never blocks: a warning. (e) Already On: never Off by itself (the caller
//! only asks before switching on).

use crate::input::{Control, DeviceId, InputRef};
use crate::level::Level;
use crate::profile::{LedTarget, ModeId, Profile, merge_of, zone_of};

/// A preset the profile uses that isn't there, with every place using it (mode, input), in the profile's
/// order: the GUI lists them, each a way to that input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingPreset {
    pub name: String,
    pub places: Vec<(ModeId, InputRef)>,
}

/// Conditions reading a zone that's gone (C13), by name, with every place reading it (mode, input) in
/// the profile's order: a device's input, so the GUI can link to it (a zone's stack shows on its axis, a merge's
/// on its first axis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrokenCondition {
    pub name: String,
    pub places: Vec<(ModeId, InputRef)>,
    /// C16: a zone to read instead ("Read Hard instead"), offered on its line, done only on a click.
    pub instead: Option<String>,
}

/// An axis linked to a shared condition, alone in its stack (A7): where its stack shows (a link to it), the
/// condition, and the profile's zone names by place, for the GUI to name what it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AloneLinked {
    pub place: (ModeId, InputRef),
    pub when: crate::condition::Conditions,
    pub zones: Vec<String>,
}

/// The linked actions left alone ([`Profile::alone_linked`]), one per stack, in the profile's order.
pub fn alone_linked(profile: &Profile) -> Vec<AloneLinked> {
    let mut found: Vec<AloneLinked> = Vec::new();
    for (s, a) in profile.alone_linked() {
        let stack = &profile.stacks[s];
        let place = (stack.mode, shown_on(profile, stack.input));
        if found.iter().any(|f| f.place == place) {
            continue;
        }
        found.push(AloneLinked {
            place,
            when: stack.actions[a].when.clone(),
            zones: profile.zones.iter().map(|z| z.name.clone()).collect(),
        });
    }
    found
}

/// The profile's broken conditions, grouped by what they read.
pub fn broken_conditions(profile: &Profile) -> Vec<BrokenCondition> {
    let mut found: Vec<BrokenCondition> = Vec::new();
    for (at, gone) in profile.broken_conditions() {
        let stack = &profile.stacks[at.stack];
        let place = (stack.mode, shown_on(profile, stack.input));
        let same = |b: &BrokenCondition| crate::same_name(&b.name, &gone.name);
        match found.iter_mut().find(|b| same(b)) {
            Some(b) if b.places.contains(&place) => {}
            Some(b) => b.places.push(place),
            None => found.push(BrokenCondition {
                name: gone.name.clone(),
                places: vec![place],
                instead: profile.suggested_zone(gone).map(str::to_string),
            }),
        }
    }
    found
}

/// What an edit breaks: the broken conditions of `after` that `before` didn't have, for the question before it
/// ("Delete merge", "Remove from profile": told first, then the user chooses).
pub fn newly_broken(before: &Profile, after: &Profile) -> Vec<BrokenCondition> {
    let old = broken_conditions(before);
    broken_conditions(after)
        .into_iter()
        .filter_map(|mut b| {
            if let Some(o) = old.iter().find(|o| crate::same_name(&o.name, &b.name)) {
                b.places.retain(|p| !o.places.contains(p));
            }
            (!b.places.is_empty()).then_some(b)
        })
        .collect()
}

/// An add-on the profile sends to or reads without having it in (P22, [`Profile::addons_away`]): removed from it, or never
/// added. Where it's used, each a link to the input: those send nothing and read as off until it's added back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddonAway {
    pub addon: DeviceId,
    pub places: Vec<(ModeId, InputRef)>,
    /// The game states' configs its states pick (`used_for`): no input to link to, each by its mode and its name.
    pub configs: Vec<(ModeId, String)>,
}

/// The profile's add-ons away, each with the places using it (a command or a game axis sent, a condition or a synced
/// cycle reading its state), in the profile's order. Not named: a shared condition linked to no action, or a merge on no
/// stack, reading one; the engine blanks it, but nothing evaluates it.
pub fn addons_away(profile: &Profile) -> Vec<AddonAway> {
    use crate::profile::{ActionKind, AxisTarget};
    let away = profile.addons_away();
    if away.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<AddonAway> = Vec::new();
    for stack in &profile.stacks {
        let mut uses: Vec<DeviceId> = Vec::new();
        // A merge of its axes (a game value merged with a stick's): read where the merge is.
        if let Some(m) = merge_of(stack.input).and_then(|m| profile.merges.get(m)) {
            uses.extend(m.from.iter().map(|i| i.device));
        }
        let reads = std::iter::once(&stack.when)
            .chain(stack.actions.iter().map(|a| &a.when))
            .flat_map(|w| &w.list)
            .filter_map(|c| c.input.input())
            .map(|i| i.device);
        uses.extend(reads);
        for a in &stack.actions {
            match &a.kind {
                ActionKind::Game { command, .. } => uses.push(DeviceId::game(&command.game)),
                ActionKind::Macro { steps, .. } => {
                    uses.extend(game_targets(std::iter::once(steps)))
                }
                ActionKind::Axis {
                    target: AxisTarget::Game(g),
                    ..
                } => uses.push(DeviceId::game(&g.game)),
                ActionKind::Cycle { rows } => {
                    uses.extend(rows.iter().filter_map(|r| r.sets).map(|i| i.device));
                    uses.extend(game_targets(rows.iter().filter_map(|r| r.steps())));
                }
                _ => {}
            }
            // A macro's wait linked to the game (P23: a finding like any read).
            uses.extend(crate::waits::action_waits(&a.kind).filter_map(|u| profile.until_game(u)));
        }
        let place = (stack.mode, shown_on(profile, stack.input));
        for addon in uses.into_iter().filter(|d| away.contains(d)) {
            match found.iter_mut().find(|f| f.addon == addon) {
                Some(f) if f.places.contains(&place) => {}
                Some(f) => f.places.push(place),
                None => found.push(AddonAway {
                    addon,
                    places: vec![place],
                    configs: Vec::new(),
                }),
            }
        }
    }
    // The game states' configs its states pick.
    for (i, g) in profile.game_states.iter().enumerate() {
        let config = (ModeId::game_state(i), g.mode.name.clone());
        let reads = g.used_for.iter().flatten().map(|input| input.device);
        for addon in reads.filter(|d| away.contains(d)) {
            match found.iter_mut().find(|f| f.addon == addon) {
                Some(f) if f.configs.contains(&config) => {}
                Some(f) => f.configs.push(config.clone()),
                None => found.push(AddonAway {
                    addon,
                    places: Vec::new(),
                    configs: vec![config.clone()],
                }),
            }
        }
    }
    found
}

/// What removing an add-on breaks (P22, its card's "Remove from profile", asked first as P16): the places using it in
/// `after` (the profile without it) that `before` didn't already have away.
pub fn newly_away(before: &Profile, after: &Profile) -> Vec<AddonAway> {
    let old = addons_away(before);
    addons_away(after)
        .into_iter()
        .filter_map(|mut a| {
            if let Some(o) = old.iter().find(|o| o.addon == a.addon) {
                a.places.retain(|p| !o.places.contains(p));
                a.configs.retain(|c| !o.configs.contains(c));
            }
            (!a.places.is_empty() || !a.configs.is_empty()).then_some(a)
        })
        .collect()
}
/// A device screens are pointed at that isn't in the profile (removed, or its last mapping deleted): nothing
/// shows there until it's back. Where from, each a link to the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreensAway {
    pub device: DeviceId,
    pub places: Vec<(ModeId, InputRef)>,
}

/// The devices away that Screen actions point at, in the profile's order. One turned off points at nothing.
pub fn screens_away(profile: &Profile) -> Vec<ScreensAway> {
    let mut found: Vec<ScreensAway> = Vec::new();
    if profile.screens().next().is_none() {
        return found;
    }
    let members = profile.members();
    for (s, a, x) in profile.screens() {
        let stack = &profile.stacks[s];
        let away = x.on.map(|on| on.device).filter(|d| !members.contains(d));
        let Some(device) = away.filter(|_| stack.actions[a].enabled) else {
            continue;
        };
        let place = (stack.mode, shown_on(profile, stack.input));
        match found.iter_mut().find(|f| f.device == device) {
            Some(f) if f.places.contains(&place) => {}
            Some(f) => f.places.push(place),
            None => found.push(ScreensAway {
                device,
                places: vec![place],
            }),
        }
    }
    found
}

/// A screen with several Screens in one mode ([`Profile::screen_clashes`]): the last one hides the others for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenShared {
    pub screen: crate::screen::DeviceScreen,
    pub places: Vec<(ModeId, InputRef)>,
}

pub fn screens_shared(profile: &Profile) -> Vec<ScreenShared> {
    (profile.screen_clashes().into_iter())
        .map(|c| ScreenShared {
            screen: c.screen,
            places: (c.inputs.iter())
                .map(|i| (c.mode, shown_on(profile, *i)))
                .collect(),
        })
        .collect()
}

/// A picture of the user's own that isn't on this PC (a shared profile, a file removed by hand): those keys show their words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureGone {
    pub picture: crate::screen::OwnPicture,
    pub places: Vec<(ModeId, InputRef)>,
}

/// The pictures `have` doesn't know, in the profile's order. A Screen turned off shows none.
pub fn pictures_gone(
    profile: &Profile,
    have: impl Fn(&crate::screen::OwnPicture) -> bool,
) -> Vec<PictureGone> {
    let mut found: Vec<PictureGone> = Vec::new();
    for (s, a, x) in profile.screens() {
        let stack = &profile.stacks[s];
        if !stack.actions[a].enabled {
            continue;
        }
        for picture in x.shows.pictures().filter(|p| !have(p)) {
            let place = (stack.mode, shown_on(profile, stack.input));
            match (found.iter_mut()).find(|f| f.picture.mark() == picture.mark()) {
                Some(f) if f.places.contains(&place) => {}
                Some(f) => f.places.push(place),
                None => found.push(PictureGone {
                    picture: picture.clone(),
                    places: vec![place],
                }),
            }
        }
    }
    found
}

/// The device input a stack shows on: itself, a zone's axis, a merge's first axis, a stepped axis's "up".
fn shown_on(profile: &Profile, input: InputRef) -> InputRef {
    let Some(z) = zone_of(input) else {
        return *profile.sources(input).first().unwrap_or(&input);
    };
    let defines = |s: &&crate::profile::Stack| {
        s.actions
            .iter()
            .any(|a| matches!(&a.kind, crate::profile::ActionKind::Zone(d) if d.zone == z))
    };
    profile
        .stacks
        .iter()
        .find(defines)
        .map_or(input, |s| shown_on(profile, s.input))
}

/// One finding of the doctor's that Switch on weighs (DESIGN.md "The doctor", point 7: go / no-go reads the doctor):
/// what to fix in the setup, with its level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupFinding {
    pub level: Level,
    pub problem: crate::setup::Problem,
}

/// The doctor's verdict on the setup, as go / no-go weighs it beside the profile's own checks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Setup {
    /// What there is to fix, worst first.
    pub found: Vec<SetupFinding>,
    /// A red among them, refused even with "Switch on anyway" (vJoy missing, no device reachable…): only a required
    /// device offline can be switched on anyway.
    pub hard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The setup's, the doctor's line: said in one line pointing to the doctor, never listed again.
    Setup(SetupFinding),
    /// A preset the profile uses isn't in the presets folder (nor deleted from the app): those axes run
    /// straight, not as they were set up.
    PresetMissing(MissingPreset),
    /// Conditions read something gone (C13): they read as off until fixed.
    BrokenCondition(BrokenCondition),
    /// Inputs its device doesn't have any more (D11: a button removed in the VPC app), yet stacked in the
    /// profile: they read nothing. A warning, never a block. Each with the mode of its first stack (the link goes there),
    /// in the profile's order.
    GoneInputs(Vec<(ModeId, InputRef)>),
    /// Conditions reading such an input: never true. A warning too, each place a link to the stack holding it.
    GoneReadByConditions(Vec<(ModeId, InputRef)>),
    /// Add-ons the profile sends to or reads without having them in (P22: removed, or never added): what uses them sends
    /// nothing and reads as off. A warning, never a block, as a removed device's reads; each place a link.
    AddonsAway(Vec<AddonAway>),
    /// Screens pointed at on devices that aren't in the profile: those show nothing. A warning, never a block,
    /// each place a link.
    ScreensAway(Vec<ScreensAway>),
    /// Inputs showing on one screen, one hiding the other for good. A warning, each place a link.
    ScreensShared(Vec<ScreenShared>),
    /// An LED preset a button links isn't on this PC (point 16: a profile from another PC, a file removed by hand):
    /// those buttons' LEDs stay dark. A warning, never a block (LEDs are an extra, G12).
    LedPresetMissing(MissingPreset),
    /// A macro preset a button links isn't on this PC (DESIGN.md "The stack editor", point 9): those buttons do nothing.
    /// A warning, never a block, as for an LED preset.
    MacroPresetMissing(MissingPreset),
    /// A saturation preset an axis links isn't on this PC: that axis is as its curve is. A warning, never a block.
    SaturationPresetMissing(MissingPreset),
    /// LED actions or a mode's colors naming a group their device doesn't have (G11: a profile from another PC, a
    /// bindings file redone): those LEDs stay dark. A warning, never a block.
    LedGroupsGone(GoneGroups),
    /// Axes linked to a shared condition left alone in their stack (A7): they rest centered unless it holds. Yellow:
    /// it works as set, it may surprise.
    AloneLinked(Vec<AloneLinked>),
    /// Pictures of the user's own that aren't on this PC: their keys show their words. Yellow: it's only a look.
    PicturesGone(Vec<PictureGone>),
    /// Devices in the profile with nothing on vJoy yet (the Pre-map button lit): they drive nothing. Orange, never a
    /// block; the footer says what to do, "Pre-map".
    Unmapped(Vec<DeviceId>),
    /// The profile has no device at all: it drives nothing. Red and a hard block, no "anyway": switching on would drive
    /// nothing.
    NoDevices,
    /// Devices the profile requires that are marked "Ignore this device" (ticked under another profile): `run`
    /// leaves them out, so their mappings would be dead. Red, with "Switch on anyway" like a required device offline.
    ///
    NotUsedRequired(Vec<DeviceId>),
    /// The same for optional devices: orange, never a block.
    NotUsedOptional(Vec<DeviceId>),
}

impl Reason {
    /// Its level (DESIGN.md GUI "Levels"): red when it warrants a no-go, orange when it only works partly.
    pub fn level(&self) -> Level {
        match self {
            Self::AloneLinked(_) | Self::PicturesGone(_) => Level::Yellow,
            Self::Setup(f) => f.level,
            Self::GoneInputs(_)
            | Self::GoneReadByConditions(_)
            | Self::AddonsAway(_)
            | Self::ScreensAway(_)
            | Self::ScreensShared(_)
            | Self::LedPresetMissing(_)
            | Self::MacroPresetMissing(_)
            | Self::SaturationPresetMissing(_)
            | Self::LedGroupsGone(_)
            | Self::Unmapped(_)
            | Self::NotUsedOptional(_) => Level::Orange,
            Self::PresetMissing(_)
            | Self::BrokenCondition(_)
            | Self::NoDevices
            | Self::NotUsedRequired(_) => Level::Red,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Go,
    /// Works partly: on, with these warnings.
    GoWithWarnings(Vec<Reason>),
    /// Refused. `anyway`: the user may still switch on, a conscious choice (only a required device missing
    /// can be overridden: without vJoy or any device, nothing would work).
    Blocked {
        reasons: Vec<Reason>,
        anyway: bool,
    },
}

impl Verdict {
    /// From the doctor's verdict on the setup (its reds refuse, its orange and yellow warn); the profile's own checks
    /// are added after (`with_…`).
    pub fn from_setup(setup: &Setup) -> Self {
        let reasons: Vec<Reason> = setup.found.iter().cloned().map(Reason::Setup).collect();
        if reasons.iter().any(|r| r.level().blocks_on()) {
            Self::Blocked {
                reasons,
                anyway: !setup.hard,
            }
        } else if reasons.is_empty() {
            Self::Go
        } else {
            Self::GoWithWarnings(reasons)
        }
    }

    /// The presets the profile uses that are missing (DESIGN.md "Axis presets"): they block like a required device
    /// missing, with "Switch on anyway". Straight isn't how the axis was set up: a lever resting at its high stop would
    /// send full output at rest.
    pub fn with_missing_presets(self, presets: &[MissingPreset]) -> Self {
        self.blocked_by(presets.iter().cloned().map(Reason::PresetMissing).collect())
    }

    /// LED presets missing (point 16): warnings, never a block.
    pub fn with_missing_led_presets(self, presets: &[MissingPreset]) -> Self {
        self.warned(
            presets
                .iter()
                .cloned()
                .map(Reason::LedPresetMissing)
                .collect(),
        )
    }

    /// Screens that show nothing, or hide one another: warnings, never a block.
    pub fn with_screens(self, away: &[ScreensAway], shared: &[ScreenShared]) -> Self {
        let away = (!away.is_empty()).then(|| Reason::ScreensAway(away.to_vec()));
        let shared = (!shared.is_empty()).then(|| Reason::ScreensShared(shared.to_vec()));
        self.warned(away.into_iter().chain(shared).collect())
    }

    /// Macro presets missing (point 9): warnings, never a block.
    pub fn with_missing_macro_presets(self, presets: &[MissingPreset]) -> Self {
        self.warned(
            presets
                .iter()
                .cloned()
                .map(Reason::MacroPresetMissing)
                .collect(),
        )
    }

    /// Saturation presets missing: warnings, never a block.
    pub fn with_missing_saturation_presets(self, presets: &[MissingPreset]) -> Self {
        self.warned(
            (presets.iter().cloned())
                .map(Reason::SaturationPresetMissing)
                .collect(),
        )
    }

    /// Broken conditions (C13): they block like a missing preset, with "Switch on anyway".
    pub fn with_broken_conditions(self, broken: &[BrokenCondition]) -> Self {
        self.blocked_by(
            broken
                .iter()
                .cloned()
                .map(Reason::BrokenCondition)
                .collect(),
        )
    }

    /// Add-ons used without being in the profile (P22): an orange warning, never a block.
    pub fn with_addons_away(self, away: &[AddonAway]) -> Self {
        let more = (!away.is_empty()).then(|| Reason::AddonsAway(away.to_vec()));
        self.warned(more.into_iter().collect())
    }

    /// Axes linked to a shared condition left alone (A7): a yellow warning, never a block.
    pub fn with_alone_linked(self, alone: &[AloneLinked]) -> Self {
        let more = (!alone.is_empty()).then(|| Reason::AloneLinked(alone.to_vec()));
        self.warned(more.into_iter().collect())
    }

    /// Pictures this PC doesn't have: a yellow warning, never a block.
    pub fn with_pictures_gone(self, gone: &[PictureGone]) -> Self {
        let more = (!gone.is_empty()).then(|| Reason::PicturesGone(gone.to_vec()));
        self.warned(more.into_iter().collect())
    }

    /// A profile with no device: a hard block (nothing to drive, nothing to switch on "anyway").
    pub fn with_no_devices(self, none: bool) -> Self {
        if !none {
            return self;
        }
        match self.blocked_by(vec![Reason::NoDevices]) {
            Self::Blocked { reasons, .. } => Self::Blocked {
                reasons,
                anyway: false,
            },
            v => v,
        }
    }

    /// Profile devices marked "Not used": the required ones block (with "anyway"), the optional ones warn.
    pub fn with_not_used(self, required: &[DeviceId], optional: &[DeviceId]) -> Self {
        let warn = (!optional.is_empty()).then(|| Reason::NotUsedOptional(optional.to_vec()));
        let block = (!required.is_empty()).then(|| Reason::NotUsedRequired(required.to_vec()));
        self.warned(warn.into_iter().collect())
            .blocked_by(block.into_iter().collect())
    }

    /// Devices with nothing on vJoy yet: a warning, never a block (the footer points to Pre-map).
    pub fn with_unmapped(self, devices: &[DeviceId]) -> Self {
        let more = (!devices.is_empty()).then(|| Reason::Unmapped(devices.to_vec()));
        self.warned(more.into_iter().collect())
    }

    /// Inputs gone from their device (D11): a warning, never a block.
    pub fn with_gone_inputs(self, gone: &GoneInputs) -> Self {
        let more = (!gone.stacks.is_empty())
            .then(|| Reason::GoneInputs(gone.stacks.clone()))
            .into_iter()
            .chain(
                (!gone.conditions.is_empty())
                    .then(|| Reason::GoneReadByConditions(gone.conditions.clone())),
            );
        self.warned(more.collect())
    }

    /// LED groups gone from their device (G11): a warning, never a block.
    pub fn with_gone_groups(self, gone: &GoneGroups) -> Self {
        let more = (!gone.is_empty()).then(|| Reason::LedGroupsGone(gone.clone()));
        self.warned(more.into_iter().collect())
    }

    /// These warnings added, never a block.
    fn warned(self, more: Vec<Reason>) -> Self {
        match self {
            Self::Go if more.is_empty() => Self::Go,
            Self::Go => Self::GoWithWarnings(more),
            Self::GoWithWarnings(mut r) => {
                r.extend(more);
                Self::GoWithWarnings(r)
            }
            Self::Blocked {
                mut reasons,
                anyway,
            } => {
                reasons.extend(more);
                Self::Blocked { reasons, anyway }
            }
        }
    }

    /// Blocked by these, unless the user switches on anyway; never lifts a hard block.
    fn blocked_by(self, missing: Vec<Reason>) -> Self {
        if missing.is_empty() {
            return self;
        }
        let missing = missing.into_iter();
        match self {
            Self::Go => Self::Blocked {
                reasons: missing.collect(),
                anyway: true,
            },
            Self::GoWithWarnings(warnings) => Self::Blocked {
                reasons: missing.chain(warnings).collect(),
                anyway: true,
            },
            Self::Blocked {
                mut reasons,
                anyway,
            } => {
                reasons.extend(missing);
                Self::Blocked { reasons, anyway }
            }
        }
    }

    /// Whether the user may switch on (with "anyway" when `anyway_ok` was asked for).
    pub fn allows(&self, anyway: bool) -> bool {
        match self {
            Self::Go | Self::GoWithWarnings(_) => true,
            Self::Blocked { anyway: a, .. } => *a && anyway,
        }
    }

    /// The reasons it gives, worst first.
    pub fn reasons(&self) -> &[Reason] {
        match self {
            Self::Go => &[],
            Self::GoWithWarnings(r) | Self::Blocked { reasons: r, .. } => r,
        }
    }

    /// The worst of its reasons; green for a plain go.
    pub fn level(&self) -> Level {
        Level::worst(self.reasons().iter().map(Reason::level))
    }
}

/// What reads inputs a device doesn't have any more (D11), for go / no-go's warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoneInputs {
    /// The gone inputs the profile has stacks for, each once, with the mode of its first stack.
    pub stacks: Vec<(ModeId, InputRef)>,
    /// The stacks holding a condition that reads a gone input ("Button 31 held" on a button removed in the VPC app is
    /// never true, and said nothing), each once, as the device view shows them (a zone's stack on its axis).
    pub conditions: Vec<(ModeId, InputRef)>,
}

impl GoneInputs {
    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty() && self.conditions.is_empty()
    }
}

/// What reads inputs a device of `devices` (its id and what it has, as last read) doesn't have any more (D11), in
/// the profile's order. A device not in `devices` (not bound, a merge) has none gone.
pub fn gone_inputs(
    profile: &Profile,
    devices: &[(DeviceId, std::collections::BTreeSet<Control>)],
) -> GoneInputs {
    let is_gone = |input: InputRef| {
        (devices.iter()).any(|(id, has)| input.device == *id && !has.contains(&input.control))
    };
    let mut gone = GoneInputs::default();
    for s in &profile.stacks {
        if is_gone(s.input) && !gone.stacks.iter().any(|(_, i)| *i == s.input) {
            gone.stacks.push((s.mode, s.input));
        }
    }
    for (at, c) in profile.conditions() {
        if c.input.input().is_some_and(is_gone) {
            let s = &profile.stacks[at.stack];
            let place = (s.mode, shown_on(profile, s.input));
            if !gone.conditions.contains(&place) {
                gone.conditions.push(place);
            }
        }
    }
    gone
}

/// The LED presets the profile's buttons link that this PC hasn't got (point 16), by name, each with the places of the
/// stacks linking it, as the device view shows them. A link to a deleted one isn't missing: it mounted as a copy.
pub fn missing_led_presets(
    profile: &Profile,
    presets: &crate::preset::Presets,
) -> Vec<MissingPreset> {
    missing_links(profile, &presets.leds)
}

/// The macro presets the profile's buttons link that this PC hasn't got (point 9), as [`missing_led_presets`]: those
/// buttons do nothing.
pub fn missing_macro_presets(
    profile: &Profile,
    presets: &crate::preset::Presets,
) -> Vec<MissingPreset> {
    missing_links(profile, &presets.macros)
}

/// The saturation presets the profile's axes link that this PC hasn't got, as [`missing_led_presets`].
pub fn missing_saturation_presets(
    profile: &Profile,
    presets: &crate::preset::Presets,
) -> Vec<MissingPreset> {
    missing_links(profile, &presets.saturations)
}

/// The links of one kind on the profile's actions its store doesn't know (nor its archive), each preset with its
/// places once.
fn missing_links<K: crate::preset_store::PresetKind>(
    profile: &Profile,
    store: &crate::preset_store::Store<K>,
) -> Vec<MissingPreset> {
    let mut found: Vec<(&crate::preset_store::PresetLink, MissingPreset)> = Vec::new();
    for s in &profile.stacks {
        for a in &s.actions {
            let Some(link) = K::link(a) else {
                continue;
            };
            if store.knows(link) {
                continue;
            }
            let place = (s.mode, shown_on(profile, s.input));
            match found.iter_mut().find(|(l, _)| *l == link) {
                Some((_, m)) if m.places.contains(&place) => {}
                Some((_, m)) => m.places.push(place),
                None => found.push((
                    link,
                    MissingPreset {
                        name: link.name.clone(),
                        places: vec![place],
                    },
                )),
            }
        }
    }
    found.into_iter().map(|(_, m)| m).collect()
}

/// What names an LED group its device doesn't have (G11), for go / no-go's warnings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GoneGroups {
    /// The stacks holding such an LED action, each once, as the device view shows them.
    pub stacks: Vec<(ModeId, InputRef)>,
    /// The modes whose colors name one, each once with the device of its first such color (its link opens that
    /// device's LED layer through the mode) and its name, in the profile's order.
    pub modes: Vec<(ModeId, DeviceId, String)>,
}

impl GoneGroups {
    pub fn is_empty(&self) -> bool {
        self.stacks.is_empty() && self.modes.is_empty()
    }
}

/// What names a group of a device in `bound` (the devices in the bindings) that the profile doesn't have, mounted or
/// its own copy (G11). A device not bound says nothing: its LEDs aren't known here (its own warning, a device
/// missing). Its own copy's missing groups are refused at load already.
pub fn gone_groups(profile: &Profile, bound: &[DeviceId]) -> GoneGroups {
    let gone = |t: LedTarget| match t {
        LedTarget::Group { device, id } => {
            bound.contains(&device) && profile.led_group(device, id).is_none()
        }
        LedTarget::Led(_) | LedTarget::All | LedTarget::ThisKey(_) => false,
    };
    let mut found = GoneGroups::default();
    for s in &profile.stacks {
        let names_one = s.led_targets().any(gone);
        let place = (s.mode, shown_on(profile, s.input));
        if names_one && !found.stacks.contains(&place) {
            found.stacks.push(place);
        }
    }
    for m in &profile.mode_leds {
        if let LedTarget::Group { device, .. } = m.target
            && gone(m.target)
            && !found.modes.iter().any(|(id, _, _)| *id == m.mode)
        {
            let name = profile.mode_name(m.mode).to_string();
            found.modes.push((m.mode, device, name));
        }
    }
    found
}

/// The add-ons a macro's steps (or a cycle's rows) send commands to.
fn game_targets<'a>(
    macros: impl Iterator<Item = &'a crate::macros::Macro>,
) -> impl Iterator<Item = DeviceId> {
    macros
        .flat_map(crate::macros::Macro::targets)
        .filter_map(|t| match t {
            crate::macros::Target::Game(c, _) => Some(DeviceId::game(&c.game)),
            _ => None,
        })
}

/// The devices to say "Nothing on vJoy yet: use Pre-map" about, among those with nothing on it (`unmapped`): all of them,
/// only while the whole profile drives nothing at all. **Any output counts**, vJoy or otherwise: a key, the
/// mouse, a game through its add-on, an LED. A device beside others that do may be there as a mode switch.
pub fn nothing_driven(profile: &Profile, unmapped: Vec<DeviceId>) -> Vec<DeviceId> {
    let members = profile.members();
    let nothing = !members.is_empty() && members.iter().all(|d| unmapped.contains(d));
    match nothing && !drives_something(profile) {
        true => unmapped,
        false => Vec::new(),
    }
}

/// Whether an action that's on outputs anything: not a mode switch nor a zone, which only steer the others.
fn drives_something(profile: &Profile) -> bool {
    use crate::profile::ActionKind;
    (profile.stacks.iter().flat_map(|s| &s.actions))
        .filter(|a| a.enabled)
        .any(|a| match &a.kind {
            ActionKind::Axis { .. }
            | ActionKind::Button { .. }
            | ActionKind::Hat { .. }
            | ActionKind::Key { .. }
            | ActionKind::Mouse { .. }
            | ActionKind::Led { .. }
            | ActionKind::Game { .. }
            | ActionKind::Macro { .. }
            | ActionKind::Brightness { .. }
            | ActionKind::Screen(_) => true,
            // Not one that only sets axes.
            ActionKind::Cycle { rows } => rows.iter().any(|r| r.steps().is_some()),
            ActionKind::Switch(_)
            | ActionKind::SetAxis(_)
            | ActionKind::Zone(_)
            | ActionKind::Saturation(_)
            | ActionKind::Trim(_) => false,
        })
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::setup::Problem;

    /// Screens pointed at a device that isn't in the profile, each place once; two inputs on one for good.
    #[test]
    fn screens_away_and_screens_shared_are_found() {
        let id = |n: u32| format!("0b1c2d3e-0000-4000-8000-00000000000{n}");
        let stack = |from: &str, screen: &str| {
            format!("[[stack]]\nfrom = {{ {from} }}\n[[stack.action]]\nscreen = {{ {screen} }}\n")
        };
        let (stick, deck) = (id(1), id(2));
        let on = |n: u32| format!("on = {{ device = \"{deck}\", button = {n} }}");
        let read = |stacks: &str| {
            let text = format!("format = 1\n[profile]\nname = \"t\"\n{stacks}");
            crate::config::parse_profile(&text).unwrap()
        };
        let button = |n: u32| format!("device = \"{stick}\", button = {n}");
        let mut text = stack(&button(1), &format!("{}, text = \"a\"", on(9)));
        text += &stack(&button(2), &format!("{}, text = \"b\"", on(9)));
        text += &stack(&button(3), &format!("{}, text = \"c\"", on(9)));
        text += &stack(&button(4), "text = \"d\"");
        text += &stack(&button(5), &format!("{}, text = \"e\"", on(9)));
        text += "enabled = false\n";
        let p = read(&text);
        let away = screens_away(&p);
        assert_eq!(away.len(), 1);
        assert_eq!(away[0].device, DeviceId(deck.parse().unwrap()));
        assert_eq!(
            away[0].places.len(),
            3,
            "not the one pointing nowhere, nor the one turned off"
        );
        let clashes = p.screen_clashes();
        assert_eq!(clashes.len(), 1);
        let inputs: Vec<Control> = clashes[0].inputs.iter().map(|i| i.control).collect();
        assert_eq!(
            inputs,
            [1, 2, 3].map(Control::Button),
            "not the one turned off"
        );
        // The deck in: nothing away. Its key's own beside another input's, in one mode: one hides the other too.
        text = stack(&button(1), &format!("{}, text = \"a\"", on(9)));
        text += &stack(
            &format!("device = \"{deck}\", button = 9"),
            &format!("{}, text = \"k\"", on(9)),
        );
        let p = read(&text);
        assert!(screens_away(&p).is_empty());
        assert_eq!(p.screen_clashes()[0].inputs.len(), 2);
        assert_eq!(
            crate::park::read_elsewhere(&p, DeviceId(deck.parse().unwrap())),
            1
        );
    }

    /// Each picture this PC lacks once, with every key's input that shows it; not one turned off.
    #[test]
    fn pictures_gone_are_found() {
        let stack = |n: u32, shows: &str, more: &str| {
            format!(
                "[[stack]]\nfrom = {{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = {n} }}\n\
                 [[stack.action]]\nscreen = {{ {shows} }}\n{more}"
            )
        };
        let two = "picture = \"up-00000001\", text = \"\", again = { picture = \"down-00000002\", text = \"\" }";
        let text = [
            stack(1, two, ""),
            stack(2, "picture = \"gear down-00000002\", text = \"Gear\"", ""),
            stack(
                3,
                "picture = \"off-00000003\", text = \"\"",
                "enabled = false\n",
            ),
            stack(4, "icon = \"gear\", text = \"\"", ""),
        ];
        let text = format!("format = 1\n[profile]\nname = \"t\"\n{}", text.concat());
        let p = crate::config::parse_profile(&text).unwrap();
        let gone = |have: &[&str]| -> Vec<(String, Vec<Control>)> {
            (pictures_gone(&p, |x| have.contains(&x.mark())).into_iter())
                .map(|g| {
                    let at = g.places.iter().map(|(_, i)| i.control).collect();
                    (g.picture.words().to_string(), at)
                })
                .collect()
        };
        let [one, two] = [1, 2].map(Control::Button);
        assert_eq!(
            gone(&[]),
            [("up".into(), vec![one]), ("down".into(), vec![one, two])]
        );
        assert_eq!(gone(&["00000002"]), [("up".into(), vec![one])]);
        assert!(gone(&["00000001", "00000002"]).is_empty());
        // Said, and never in the way of Switch on.
        let none = pictures_gone(&p, |_| true);
        assert_eq!(Verdict::Go.with_pictures_gone(&none), Verdict::Go);
        let all = pictures_gone(&p, |_| false);
        let Verdict::GoWithWarnings(said) = Verdict::Go.with_pictures_gone(&all) else {
            panic!("never a block");
        };
        assert_eq!(said[0].level(), Level::Yellow);
    }

    /// "Nothing on vJoy yet": a profile with no output at all, whatever its list holds; any output, vJoy or not, and it isn't said.
    #[test]
    fn any_output_is_no_nothing_on_vjoy() {
        let id = DeviceId(uuid::Uuid::from_u128(1));
        let warns = |action: &str| {
            let stack = match action {
                "" => String::new(),
                a => format!(
                    "\n[[stack]]\nfrom = {{ device = \"{}\", button = 1 }}\n[[stack.action]]\n{a}\n",
                    id.0
                ),
            };
            let text = format!(
                "format = 1\n\n[profile]\nname = \"P\"\n\n[[device]]\nid = \"{}\"\n\n[[game]]\nname = \"msfs\"\n\n[[mode]]\nid = \"m1\"\nname = \"M\"\n{stack}",
                id.0
            );
            let p = crate::config::parse_profile(&text).unwrap();
            !super::nothing_driven(&p, vec![id]).is_empty()
        };
        assert!(warns(""), "an add-on in the list, nothing sent to it");
        assert!(warns("switch = { temporary = \"m1\" }"));
        assert!(warns("to = { key = \"F1\" }\nenabled = false"));
        for output in [
            "to = { vjoy = 1, button = 1 }",
            "to = { key = \"F1\" }",
            "to = { mouse = \"left\" }",
            "to = { game = \"msfs\", name = \"GEAR_TOGGLE\" }",
        ] {
            assert!(!warns(output), "{output}");
        }
    }

    #[test]
    fn inputs_gone_from_their_device_warn_never_block() {
        let id = DeviceId(Uuid::from_u128(1));
        let mut p = Profile::default();
        for control in [Control::Button(3), Control::Button(1), Control::Button(3)] {
            p.stacks.push(crate::profile::Stack {
                input: InputRef {
                    device: id,
                    control,
                },
                mode: ModeId::DEFAULT,
                actions: Vec::new(),
                when: Default::default(),
            });
        }
        // The rudder has 2 buttons now: its button 3 is gone, once.
        let has = std::collections::BTreeSet::from([Control::Button(1), Control::Button(2)]);
        let three = InputRef {
            device: id,
            control: Control::Button(3),
        };
        // Button 1's stack also holds a condition reading button 3, twice: once said.
        let held = crate::condition::Condition {
            input: crate::condition::Reads::Input(three),
            test: crate::condition::Test::Held,
            not: false,
        };
        p.stacks[1].when.list = vec![held.clone(), held];
        let gone = gone_inputs(&p, &[(id, has.clone())]);
        assert_eq!(gone.stacks, [(ModeId::DEFAULT, three)]);
        assert_eq!(gone.conditions, [(ModeId::DEFAULT, p.stacks[1].input)]);
        assert!(gone_inputs(&p, &[]).is_empty(), "not bound: nothing said");
        let v = Verdict::Go.with_gone_inputs(&gone);
        assert!(v.allows(false));
        assert_eq!(v.level(), Level::Orange);
        assert_eq!(v.reasons().len(), 2, "the stacks and the conditions apart");
        assert_eq!(
            Verdict::Go.with_gone_inputs(&GoneInputs::default()),
            Verdict::Go
        );
        // Only a condition reads a gone input: said alone.
        p.stacks.remove(2);
        p.stacks.remove(0);
        let gone = gone_inputs(&p, &[(id, has)]);
        assert!(gone.stacks.is_empty());
        assert_eq!(gone.conditions.len(), 1);
    }

    #[test]
    fn each_reason_keeps_its_own_level_in_a_blocked_verdict() {
        // A required device and an optional one offline: blocked, but the optional one stays orange.
        let v = Verdict::from_setup(&setup(&[offline(1, true), offline(2, false)], false));
        let levels: Vec<Level> = v.reasons().iter().map(Reason::level).collect();
        assert_eq!(levels, [Level::Red, Level::Orange]);
        assert_eq!(v.level(), Level::Red);
        assert_eq!(Verdict::Go.level(), Level::Green);
        let partly = Verdict::from_setup(&setup(&[offline(2, false)], false));
        assert_eq!(partly.level(), Level::Orange);
    }

    fn offline(n: u128, required: bool) -> (Level, Problem) {
        let level = if required { Level::Red } else { Level::Orange };
        let device = DeviceId(Uuid::from_u128(n));
        let doubt = false;
        (
            level,
            Problem::DeviceOffline {
                device,
                required,
                doubt,
            },
        )
    }

    fn setup(found: &[(Level, Problem)], hard: bool) -> Setup {
        Setup {
            found: (found.iter().cloned())
                .map(|(level, problem)| SetupFinding { level, problem })
                .collect(),
            hard,
        }
    }

    #[test]
    fn all_there_is_go() {
        let v = Verdict::from_setup(&Setup::default());
        assert_eq!(v, Verdict::Go);
        assert!(v.allows(false));
    }

    #[test]
    fn an_optional_device_missing_is_a_warning() {
        let v = Verdict::from_setup(&setup(&[offline(2, false)], false));
        assert!(matches!(v, Verdict::GoWithWarnings(ref r) if r.len() == 1));
        assert!(v.allows(false));
    }

    #[test]
    fn a_required_device_missing_blocks_unless_anyway() {
        let v = Verdict::from_setup(&setup(&[offline(2, true)], false));
        assert!(matches!(v, Verdict::Blocked { anyway: true, .. }));
        assert!(!v.allows(false));
        assert!(v.allows(true));
    }

    #[test]
    fn a_missing_preset_blocks_unless_anyway_and_never_lifts_a_hard_block() {
        let names = [MissingPreset {
            name: "Soft pitch".into(),
            places: vec![],
        }];
        let v = Verdict::from_setup(&Setup::default()).with_missing_presets(&names);
        assert_eq!(
            v,
            Verdict::Blocked {
                reasons: vec![Reason::PresetMissing(names[0].clone())],
                anyway: true
            }
        );
        assert!(!v.allows(false));
        assert!(v.allows(true));
        // With a warning: blocked, the warning kept.
        let v =
            Verdict::from_setup(&setup(&[offline(2, false)], false)).with_missing_presets(&names);
        assert!(matches!(v, Verdict::Blocked { ref reasons, anyway: true } if reasons.len() == 2));
        // No vJoy: still blocked for good, the preset said too.
        let v = Verdict::from_setup(&setup(&[(Level::Red, Problem::VjoyMissing)], true))
            .with_missing_presets(&names);
        assert!(matches!(v, Verdict::Blocked { ref reasons, anyway: false } if reasons.len() == 2));
        // None missing: unchanged.
        let go = Verdict::from_setup(&Setup::default());
        assert_eq!(go.clone().with_missing_presets(&[]), go);
    }

    #[test]
    fn broken_conditions_block_unless_anyway_grouped_by_name() {
        // C13: two conditions on "Hard" (one on a zone's stack, shown on its axis), one on a merge.
        let id = "00000000-0000-0000-0000-000000000001";
        let text = format!(
            "format = 1
[profile]
name = \"t\"

\n             [[stack]]
from = {{ device = \"{id}\", button = 1 }}
when = [{{ zone = \"z2\", was = \"Hard\" }}, {{ zone = \"z3\", was = \"Brakes\" }}]
\n             [[stack.action]]
to = {{ vjoy = 1, button = 1 }}

\n             [[stack]]
from = {{ device = \"{id}\", axis = \"z\" }}
\n             [[stack.action]]
zone = {{ id = \"z1\", name = \"Soft\", in = [0, 50] }}

\n             [[stack]]
from = {{ zone = \"z1\" }}
when = [{{ zone = \"z2\", was = \"Hard\", not = true }}]
\n             [[stack.action]]
to = {{ vjoy = 1, button = 2 }}
"
        );
        let p = crate::config::parse_profile(&text).unwrap();
        let broken = broken_conditions(&p);
        let input = |control| InputRef {
            device: DeviceId(Uuid::from_u128(1)),
            control,
        };
        use crate::input::{Axis, Control};
        assert_eq!(broken.len(), 2);
        assert_eq!(broken[0].name, "Hard");
        assert_eq!(
            broken[0].places,
            [
                (ModeId::DEFAULT, input(Control::Button(1))),
                (ModeId::DEFAULT, input(Control::Axis(Axis::Z)))
            ]
        );
        assert_eq!(broken[1].name, "Brakes");
        let v = Verdict::from_setup(&Setup::default()).with_broken_conditions(&broken);
        assert!(matches!(v, Verdict::Blocked { ref reasons, anyway: true } if reasons.len() == 2));
        assert!(v.allows(true));
    }

    #[test]
    fn a_vjoy_change_running_blocks_switch_on_even_anyway() {
        // Switched on mid-restart, vJoy would let go of the devices just taken.
        let v = Verdict::from_setup(&setup(&[(Level::Red, Problem::VjoyChanging)], true));
        let Verdict::Blocked { reasons, anyway } = &v else {
            panic!()
        };
        assert_eq!(reasons.len(), 1);
        assert!(!anyway);
        assert!(!v.allows(true));
    }

    /// A device ticked Not used under another profile, then needed by this one.
    #[test]
    fn a_profile_device_marked_not_used_is_red_when_required_orange_when_optional() {
        let a = DeviceId(Uuid::from_u128(1));
        let b = DeviceId(Uuid::from_u128(2));
        assert_eq!(Verdict::Go.with_not_used(&[], &[]), Verdict::Go);
        assert_eq!(
            Verdict::Go.with_not_used(&[], &[b]),
            Verdict::GoWithWarnings(vec![Reason::NotUsedOptional(vec![b])])
        );
        let v = Verdict::Go.with_not_used(&[a], &[b]);
        assert_eq!(
            v,
            Verdict::Blocked {
                reasons: vec![
                    Reason::NotUsedRequired(vec![a]),
                    Reason::NotUsedOptional(vec![b])
                ],
                anyway: true,
            }
        );
        assert!(v.allows(true) && !v.allows(false));
        assert_eq!(Reason::NotUsedRequired(vec![a]).level(), Level::Red);
        assert_eq!(Reason::NotUsedOptional(vec![b]).level(), Level::Orange);
    }

    #[test]
    fn no_vjoy_or_no_device_at_all_blocks_for_good() {
        let v = Verdict::from_setup(&setup(&[(Level::Red, Problem::VjoyMissing)], true));
        assert!(matches!(v, Verdict::Blocked { anyway: false, .. }));
        assert!(!v.allows(true));
        // Only notes: it goes.
        let notes = setup(&[], false);
        assert_eq!(Verdict::from_setup(&notes), Verdict::Go);
        // An orange one alone warns, never blocks.
        let v = Verdict::from_setup(&setup(&[(Level::Orange, Problem::HidHideMissing)], false));
        assert!(matches!(v, Verdict::GoWithWarnings(_)));
        // A profile with no device: red, a hard block, whatever came before.
        let v = Verdict::Go.with_no_devices(true);
        assert_eq!(
            v,
            Verdict::Blocked {
                reasons: vec![Reason::NoDevices],
                anyway: false
            }
        );
        assert_eq!(Reason::NoDevices.level(), Level::Red);
        let v = Verdict::from_setup(&setup(&[(Level::Orange, Problem::HidHideMissing)], false))
            .with_no_devices(true);
        assert!(matches!(v, Verdict::Blocked { anyway: false, .. }));
        assert!(!v.allows(true));
        assert_eq!(Verdict::Go.with_no_devices(false), Verdict::Go);
        // Nothing pre-mapped stays an orange warning, no question.
        let v = Verdict::Go.with_unmapped(&[DeviceId(uuid::Uuid::from_u128(1))]);
        assert!(matches!(v, Verdict::GoWithWarnings(_)));
    }

    #[test]
    fn led_groups_gone_from_their_device_warn_never_block() {
        const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";
        let text = format!(
            "format = 1
[profile]
name = \"G11\"
\n             leds = [{{ device = \"{THROTTLE}\", group = \"g5\", color = \"white\" }}]

\n             [[stack]]
from = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}
\n             [[stack.action]]
to = {{ device = \"{THROTTLE}\", group = \"g5\", color = \"red\" }}
\n             [[stack.action]]
to = {{ device = \"{THROTTLE}\", group = \"g5\", color = \"blue\" }}
"
        );
        let mut p = crate::config::parse_profile(&text).unwrap();
        let throttle = DeviceId(THROTTLE.parse().unwrap());
        let gone = gone_groups(&p, &[throttle]);
        assert_eq!(
            gone.stacks,
            [(ModeId::DEFAULT, p.stacks[0].input)],
            "once per stack"
        );
        assert_eq!(gone.modes.len(), 1);
        assert_eq!(gone.modes[0].0, ModeId::DEFAULT);
        assert!(gone_groups(&p, &[]).is_empty(), "not bound: nothing said");
        let v = Verdict::Go.with_gone_groups(&gone);
        assert!(v.allows(false), "never a block");
        assert_eq!(v.level(), Level::Orange);
        // The device has that group (mounted from its bindings): nothing to say.
        p.led_groups.push(crate::profile::LedGroup {
            id: crate::profile::ItemId(5),
            name: "Weapons".into(),
            device: throttle,
            leds: Vec::new(),
            origin: None,
            mounted: true,
        });
        assert!(gone_groups(&p, &[throttle]).is_empty());
    }
}
