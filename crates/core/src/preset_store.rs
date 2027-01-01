//! One logic for every kind of preset (DESIGN.md "Identity and names", "Presets by ID"): curves, LEDs and macros each
//! keep only what's their own ([`PresetKind`]: where an action's link sits, how a preset goes onto an action, what "Save
//! as preset" takes from one); the store ([`Store`]), mounting, "used by", Load / Detach / Save as, an edit for all, a
//! delete and a rename are written once here. A new kind of preset implements [`PresetKind`] and gets them all.
//!
//! **Linked by ID**: each preset has a UUID, PC-wide and fixed for life ([`PresetId`]); a profile links it with the name
//! beside it for a reader ([`PresetLink`]). A rename touches only the preset's file ([`Store::rename`]), never a profile,
//! so no profile's Ctrl+Z can break a link. Today's files still read: a link by name is found by name once at [`mount`]
//! and carries the ID from then on (written at the next save); a preset file with no `id` gets one at [`Store::load`]
//! (the caller writes it back).

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::condition::Conditions;
use crate::preset::Place;
use crate::profile::{Action, ActionKind, ItemId, LedLine, Profile};
use crate::same_name;

/// A preset's hidden ID: a UUID (as devices: a file copied between PCs is the same preset, no collision to think of).
pub type PresetId = Uuid;

/// A new preset's ID.
pub fn new_id() -> PresetId {
    Uuid::new_v4()
}

/// The namespace of the IDs derived at load (fixed for life: changing it changes every derived ID).
const DERIVED: Uuid = Uuid::from_u128(0x6a3b_9c1e_5f27_4d80_9e41_c2b7_0d58_f316);

/// The ID of a preset file with none: from its name (trimmed, lower case), so it's **the same at every load even when
/// the file can't be written back** (read-only, locked by a sync tool: a random one would change at each launch and a
/// profile linking it would lose its preset). With its kind ([`PresetKind::KIND`]): a curve and an
/// LED preset of one name are two presets. Bonus: the same-named preset of today's files
/// on two PCs gets one ID, as "a copy from another PC is the same preset" wants.
fn id_from_name(kind: &str, name: &str) -> PresetId {
    Uuid::new_v5(
        &DERIVED,
        format!("{kind}/{}", name.trim().to_lowercase()).as_bytes(),
    )
}

/// A duplicate's new ID (a file copied by hand): from the ID it copied and its file's stem, stable too.
fn id_for_duplicate(old: PresetId, stem: &str) -> PresetId {
    Uuid::new_v5(&DERIVED, format!("{old}/{stem}").as_bytes())
}

/// A profile's link to a preset: its ID, and its name beside it for a reader and a missing preset's orange line
/// (`preset = { id = "…", name = "Soft stick" }`). A link from today's files has no ID until [`mount`] finds it by
/// name (`preset = "Soft stick"`, still read; also how a link to a preset missing since then is written).
#[derive(Debug, Clone)]
pub struct PresetLink {
    pub id: Option<PresetId>,
    /// What's shown; refreshed from the preset at each mount. Never what's followed when there's an ID.
    pub name: String,
}

impl PresetLink {
    /// A link to this preset.
    pub fn of<K: PresetKind>(preset: &K) -> Self {
        Self {
            id: Some(preset.id()),
            name: preset.name().to_string(),
        }
    }

    /// A link by name only, as today's files have them.
    pub fn by_name(name: impl Into<String>) -> Self {
        Self {
            id: None,
            name: name.into(),
        }
    }

    /// Whether it points at this preset: by ID, or by name for a link by name only.
    pub fn is<K: PresetKind>(&self, preset: &K) -> bool {
        match self.id {
            Some(id) => id == preset.id(),
            None => same_name(&self.name, preset.name()),
        }
    }

    /// The same preset at run time (two buttons running one macro preset, Q1): its ID, else its name in lower case.
    pub fn key(&self) -> String {
        match self.id {
            Some(id) => id.to_string(),
            None => self.name.to_lowercase(),
        }
    }
}

/// Only the ID counts when both have one (the name beside it is only shown: a rename never changes a profile, so a
/// profile with an older name is the same profile); else the names, case aside (a link from today's files).
///
/// Not transitive when one side has no ID: A(id1, "x") = B(none, "x") = C(id2, "x"), yet A ≠ C. Harmless while only
/// [`mount`] makes links by name (it replaces them with the ID at once), so two links compared are both by ID or a
/// file not mounted yet.
impl PartialEq for PresetLink {
    fn eq(&self, other: &Self) -> bool {
        match (self.id, other.id) {
            (Some(a), Some(b)) => a == b,
            _ => same_name(&self.name, &other.name),
        }
    }
}

/// Reflexive and symmetric; transitive between links of one kind (both by ID, or both by name), which is all a mounted
/// profile holds (see `PartialEq` above): lets a condition list carrying its light's link stay `Eq`.
impl Eq for PresetLink {}

/// Why "Save as preset" or a rename was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetError {
    /// Empty, or only spaces.
    NoName,
    /// Another preset of that kind on this PC has it (case aside).
    NameTaken,
    /// The action isn't one of this kind (or isn't there).
    WrongAction,
    /// An LED action naming a group of the profile's own copy that no device group is behind (made in this
    /// profile): a preset is the PC's, only the device's own groups go in it.
    ProfileGroup,
    /// No preset with that ID (a rename).
    NotThere,
}

/// What's a kind's own: the rest is written once, here.
pub trait PresetKind: Clone {
    /// "preset", "LED preset", "macro preset": in messages.
    const WHAT: &'static str;
    /// "curves", "leds", "macros": **fixed for life**, it goes into the IDs derived at load (two kinds never share one:
    /// a curve "Gear" and an LED preset "Gear" are two presets), and it's its folder's name.
    const KIND: &'static str;
    fn id(&self) -> PresetId;
    fn name(&self) -> &str;
    fn set_id(&mut self, id: PresetId);
    fn set_name(&mut self, name: String);
    /// The action's link to a preset of this kind, if it has one.
    fn link(action: &Action) -> Option<&PresetLink>;
    /// The action's link and its deleted preset's name ("copied from deleted preset"), when it's an action of this
    /// kind (an axis action for a curve).
    fn slots(action: &mut Action) -> Option<(&mut Option<PresetLink>, &mut Option<String>)>;
    /// The preset's content on the `a`-th action of the `s`-th stack (mount, "Load preset", an edit for all); the
    /// whole profile, for a kind reading more of it (an LED preset's groups).
    fn put(&self, profile: &mut Profile, s: usize, a: usize);
    /// "Save as preset": the `a`-th action of the `s`-th stack's content, as a preset with this ID and name.
    fn from_action(
        profile: &Profile,
        s: usize,
        a: usize,
        id: PresetId,
        name: &str,
    ) -> Result<Self, PresetError>;
    /// A link to a preset this PC hasn't got, at mount: what the action does meanwhile (a macro: nothing).
    fn when_missing(_action: &mut Action) {}
    /// No longer linked, its preset deleted or detached: what was the preset's in the profile, not its own, goes.
    fn unlinked(_action: &mut Action) {}
    /// A condition's light's link to a preset of this kind (DESIGN.md "A condition's light": LED presets only).
    fn light_link(_when: &Conditions) -> Option<&PresetLink> {
        None
    }
    /// A condition's light's link and its deleted preset's name, when a light can take this kind.
    fn light_slots(
        _when: &mut Conditions,
    ) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        None
    }
    /// The preset's content as a light of this profile shows it (an LED preset's "Press" list).
    fn light_lines(&self, _profile: &Profile) -> Vec<LedLine> {
        Vec::new()
    }
}

/// The presets of one kind on this PC, and the deleted ones still archived (a link to one still loads: [`mount`]).
#[derive(Debug, Clone)]
pub struct Store<K> {
    list: Vec<K>,
    /// Every archived copy, with its number (`soft-pitch-3` is 3): the newest wins.
    deleted: Vec<(u32, K)>,
}

impl<K> Default for Store<K> {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            deleted: Vec::new(),
        }
    }
}

/// A preset fixed while loading: its file is the caller's to write again.
#[derive(Debug, Clone, PartialEq)]
pub struct Fixed<K> {
    /// Its file's stem, as given to [`Store::load`].
    pub stem: String,
    /// As fixed.
    pub preset: K,
    /// Its name before, when another preset had it ("Gear" became "Gear 2"): an orange line says so.
    pub renamed_from: Option<String>,
    /// Its ID was new: none in the file (today's files, silent), or another file's (a copy by hand, said).
    pub id: Option<IdFix>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdFix {
    /// The file had none.
    Given,
    /// Another file had it.
    Duplicate,
}

impl<K: PresetKind> Store<K> {
    /// The presets of a folder, `(file stem, preset)` in the folder's order (a preset read with no `id` has the nil
    /// one), and its `deleted\` archive. **Never refuses a file**: one with no ID gets one, a second with an ID already
    /// taken gets a new one, a second with a name already taken is renamed ("Gear 2"); each fix is returned for its file
    /// to be written again.
    pub fn load(files: Vec<(String, K)>, archived: Vec<(String, K)>) -> (Self, Vec<Fixed<K>>) {
        let names: Vec<String> = files.iter().map(|(_, p)| p.name().to_string()).collect();
        let mut list: Vec<K> = Vec::new();
        let mut fixed = Vec::new();
        for (stem, mut preset) in files {
            // Derived, never random: the same at the next load if the fix can't be written back.
            let taken = |id: PresetId| list.iter().any(|q| q.id() == id);
            let id = if preset.id().is_nil() {
                let mut new = id_from_name(K::KIND, preset.name());
                if taken(new) {
                    // Two files of the same name with no ID: the second is told apart by its file.
                    new = id_for_duplicate(new, &stem);
                }
                preset.set_id(new);
                Some(IdFix::Given)
            } else if taken(preset.id()) {
                preset.set_id(id_for_duplicate(preset.id(), &stem));
                Some(IdFix::Duplicate)
            } else {
                None
            };
            let renamed_from = if list.iter().any(|q| same_name(q.name(), preset.name())) {
                let was = preset.name().to_string();
                // Free among every file's name, so a later "Gear 2" isn't renamed in turn.
                preset.set_name(free_name(&was, |n| {
                    (names.iter()).any(|m| same_name(m, n))
                        || (list.iter()).any(|q| same_name(q.name(), n))
                }));
                Some(was)
            } else {
                None
            };
            if id.is_some() || renamed_from.is_some() {
                fixed.push(Fixed {
                    stem,
                    preset: preset.clone(),
                    renamed_from,
                    id,
                });
            }
            list.push(preset);
        }
        let deleted = archived
            .into_iter()
            .map(|(stem, mut preset)| {
                if preset.id().is_nil() {
                    // An archive from before IDs: only a link by name can find it; derived, as above, so it's stable.
                    preset.set_id(id_for_duplicate(
                        id_from_name(K::KIND, preset.name()),
                        &stem,
                    ));
                }
                (copy_number(&stem, preset.name()), preset)
            })
            .collect();
        (Self { list, deleted }, fixed)
    }

    /// These presets, nothing archived; fixed as [`Store::load`] does, the fixes dropped (tests, a dry run).
    pub fn new(list: Vec<K>) -> Self {
        Self::load(
            list.into_iter().map(|p| (String::new(), p)).collect(),
            Vec::new(),
        )
        .0
    }

    /// The same, with this archive (`(file stem, preset)`).
    pub fn with_deleted(list: Vec<K>, archived: Vec<(String, K)>) -> Self {
        Self::load(
            list.into_iter().map(|p| (String::new(), p)).collect(),
            archived,
        )
        .0
    }

    pub fn iter(&self) -> impl Iterator<Item = &K> {
        self.list.iter()
    }

    pub fn get(&self, id: PresetId) -> Option<&K> {
        self.list.iter().find(|p| p.id() == id)
    }

    /// By name, case aside: "Save as preset"'s check, the CLI.
    pub fn by_name(&self, name: &str) -> Option<&K> {
        self.list.iter().find(|p| same_name(p.name(), name))
    }

    /// The preset a link points at: by its ID, or by name for a link by name only. Never by name when there's an ID
    /// (a preset of the same name with another ID is another preset).
    pub fn find(&self, link: &PresetLink) -> Option<&K> {
        self.list.iter().find(|p| link.is(*p))
    }

    /// The deleted preset a link points at, its newest copy: only for links ([`mount`]), never offered as a preset.
    pub fn find_deleted(&self, link: &PresetLink) -> Option<&K> {
        (self.deleted.iter())
            .filter(|(_, p)| link.is(p))
            .max_by_key(|(n, _)| *n)
            .map(|(_, p)| p)
    }

    /// Whether a link loads: its preset is here, or archived (it mounts as a copy).
    pub fn knows(&self, link: &PresetLink) -> bool {
        self.find(link).is_some() || self.find_deleted(link).is_some()
    }

    /// Whether `name` is free for a preset (the one with ID `except` aside: its own rename).
    pub fn name_free(&self, name: &str, except: Option<PresetId>) -> bool {
        let others = (self.list.iter())
            .filter(|p| Some(p.id()) != except)
            .map(|p| p.name());
        crate::name_free(name, others)
    }

    /// A rename: the preset with its new name, for the caller to write **to its own file only**; no profile changes
    /// (they link the ID). Same name with another case is a rename too.
    pub fn rename(&self, id: PresetId, new: &str) -> Result<K, PresetError> {
        let new = new.trim();
        if new.is_empty() {
            return Err(PresetError::NoName);
        }
        if !self.name_free(new, Some(id)) {
            return Err(PresetError::NameTaken);
        }
        let mut preset = self.get(id).cloned().ok_or(PresetError::NotThere)?;
        preset.set_name(new.to_string());
        Ok(preset)
    }
}

/// "Gear 2", "Gear 3"…: the first that `taken` doesn't hold.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|n| !taken(n))
        .expect("a free number")
}

/// The archive's number at the end of a deleted preset's file stem: `soft-pitch-3` is 3, `soft-pitch` is 1 (the
/// first copy). Only when the rest is the preset's own file stem ([`crate::preset::file_stem`]): plane names carry
/// numbers, so "F-16" (`f-16`) is a first copy, not copy 16. A file renamed by hand counts as a first copy.
pub(crate) fn copy_number(stem: &str, name: &str) -> u32 {
    let own = crate::preset::file_stem(name);
    stem.strip_prefix(own.as_str())
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|n| n.parse().ok())
        .filter(|&n| n >= 2)
        .unwrap_or(1)
}

/// The actions of this kind linked to the preset, (stack, action) in the profile's order.
pub fn linked<K: PresetKind>(profile: &Profile, preset: &K) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (s, stack) in profile.stacks.iter().enumerate() {
        for (a, action) in stack.actions.iter().enumerate() {
            if K::link(action).is_some_and(|l| l.is(preset)) {
                found.push((s, a));
            }
        }
    }
    found
}

/// An action's preset link, whatever its kind (a curve on an axis action, an LED or a macro preset).
fn any_link(action: &Action) -> Option<&PresetLink> {
    use crate::{
        led_preset::LedPreset, macro_preset::MacroPreset, preset::Preset,
        saturation::SaturationPreset,
    };
    // A saturation's own before its screen's light's.
    Preset::link(action)
        .or_else(|| SaturationPreset::link(action))
        .or_else(|| LedPreset::link(action))
        .or_else(|| MacroPreset::link(action))
}

/// Whether `action`, put in `actions` at `a` (None: added), would be **the same action twice in one stack**: another
/// action there has the same preset on the same output (a macro twice is not how a macro runs twice). The same curve on
/// two vJoy axes is two outputs: fine. A macro or an LED action has one output per stack.
pub fn twice_in_stack(actions: &[Action], a: Option<usize>, action: &Action) -> bool {
    let Some(link) = any_link(action) else {
        return false;
    };
    let others = (actions.iter().enumerate())
        .filter(|&(i, _)| Some(i) != a)
        .map(|(_, b)| b);
    taken_in(others, action, link)
}

/// Whether `action` linked to `link` would be the same action twice among `others` (the rest of its stack): Load
/// preset grays that preset ("already in this stack"). See [`twice_in_stack`].
pub fn taken_in<'a>(
    others: impl IntoIterator<Item = &'a Action>,
    action: &Action,
    link: &PresetLink,
) -> bool {
    let same_output = |b: &Action| match (&action.kind, &b.kind) {
        (ActionKind::Axis { target: x, .. }, ActionKind::Axis { target: y, .. }) => x == y,
        (ActionKind::Saturation(x), ActionKind::Saturation(y)) => x.target == y.target,
        (ActionKind::Screen(x), ActionKind::Screen(y)) => x.on == y.on,
        (x, y) => std::mem::discriminant(x) == std::mem::discriminant(y),
    };
    (others.into_iter()).any(|b| same_output(b) && any_link(b) == Some(link))
}

fn slots<K: PresetKind>(
    profile: &mut Profile,
    s: usize,
    a: usize,
) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
    K::slots(profile.stacks.get_mut(s)?.actions.get_mut(a)?)
}

/// Mounts the presets of this kind a profile uses: each linked action gets its preset's content, and its link the ID
/// and the preset's name as it is now (a link by name from today's files is found by name, once). A link to a deleted
/// preset gets the deleted one's content and becomes a marked copy, as if it had been there when the preset was
/// deleted ([`delete`]): an undo, a Cancel, an archived stack or a profile that didn't load can
/// bring such a link back, and nothing on the device changes. Returns what's missing, with where.
pub fn mount<K: PresetKind>(profile: &mut Profile, store: &Store<K>) -> Vec<String> {
    let mut problems = Vec::new();
    for s in 0..profile.stacks.len() {
        for a in 0..profile.stacks[s].actions.len() {
            let Some(link) = K::link(&profile.stacks[s].actions[a]).cloned() else {
                continue;
            };
            if let Some(preset) = store.find(&link) {
                preset.put(profile, s, a);
                if let Some((l, _)) = slots::<K>(profile, s, a) {
                    *l = Some(PresetLink::of(preset));
                }
            } else if let Some(preset) = store.find_deleted(&link) {
                preset.put(profile, s, a);
                if let Some((l, was)) = slots::<K>(profile, s, a) {
                    *l = None;
                    *was = Some(preset.name().to_string());
                }
                K::unlinked(&mut profile.stacks[s].actions[a]);
            } else {
                K::when_missing(&mut profile.stacks[s].actions[a]);
                problems.push(format!(
                    "stack {}, action {}: no {} \"{}\" in the presets folder",
                    s + 1,
                    a + 1,
                    K::WHAT,
                    link.name
                ));
            }
        }
    }
    // The lights linked to a preset of this kind, the same way; a missing one lights nothing meanwhile.
    for at in light_places(profile) {
        let Some(link) = conditions(profile, at).and_then(K::light_link).cloned() else {
            continue;
        };
        if let Some(preset) = store.find(&link) {
            put_light(profile, at, preset, Some(PresetLink::of(preset)), None);
        } else if let Some(preset) = store.find_deleted(&link) {
            put_light(profile, at, preset, None, Some(preset.name().to_string()));
        } else {
            problems.push(format!(
                "{}: no {} \"{}\" in the presets folder",
                at.words(profile),
                K::WHAT,
                link.name
            ));
        }
    }
    profile.sync_shared();
    problems
}

/// A condition list carrying a light where a preset can be linked (DESIGN.md "A condition's light", presets linked as a
/// button's): a stack's own conditions, an action's own (never a linked action's copy of its shared condition), a
/// shared condition's (its linked actions' copies follow it, [`Profile::sync_shared`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LightAt {
    /// The `s`-th stack's own conditions.
    Stack(usize),
    /// The `a`-th action of the `s`-th stack's own conditions.
    Action(usize, usize),
    /// The shared condition with this ID.
    Shared(ItemId),
}

impl LightAt {
    /// Where it is, in the problem lines' words ("stack 3, its light").
    fn words(self, profile: &Profile) -> String {
        match self {
            Self::Stack(s) => format!("stack {}, its light", s + 1),
            Self::Action(s, a) => format!("stack {}, action {}, its light", s + 1, a + 1),
            Self::Shared(id) => match profile.linked_to(id).first() {
                Some(&(s, a)) => format!("stack {}, action {}, its shared light", s + 1, a + 1),
                None => "a shared condition's light".to_string(),
            },
        }
    }

    /// Where it's shown, as a preset's place `(stack, action)`: an action's own (it was the
    /// stack's first), a shared condition's first linked action, a stack's light at its first ("used by" lists it there).
    pub fn place(self, profile: &Profile) -> Option<(usize, usize)> {
        match self {
            Self::Stack(s) => Some((s, 0)),
            Self::Action(s, a) => Some((s, a)),
            Self::Shared(id) => profile.linked_to(id).first().copied(),
        }
    }
}

/// Every place a light can be linked, in the profile's order (the shared conditions last).
pub fn light_places(profile: &Profile) -> Vec<LightAt> {
    let mut found = Vec::new();
    for (s, stack) in profile.stacks.iter().enumerate() {
        found.push(LightAt::Stack(s));
        for (a, action) in stack.actions.iter().enumerate() {
            if action.shared.is_none() {
                found.push(LightAt::Action(s, a));
            }
        }
    }
    found.extend(profile.shared.iter().map(|c| LightAt::Shared(c.id)));
    found
}

/// The condition list at that place.
pub fn conditions(profile: &Profile, at: LightAt) -> Option<&Conditions> {
    match at {
        LightAt::Stack(s) => Some(&profile.stacks.get(s)?.when),
        LightAt::Action(s, a) => Some(&profile.stacks.get(s)?.actions.get(a)?.when),
        LightAt::Shared(id) => Some(&profile.shared_condition(id)?.when),
    }
}

fn conditions_mut(profile: &mut Profile, at: LightAt) -> Option<&mut Conditions> {
    match at {
        LightAt::Stack(s) => Some(&mut profile.stacks.get_mut(s)?.when),
        LightAt::Action(s, a) => Some(&mut profile.stacks.get_mut(s)?.actions.get_mut(a)?.when),
        LightAt::Shared(id) => Some(&mut profile.shared.iter_mut().find(|c| c.id == id)?.when),
    }
}

/// The preset's lines on the light at `at`, with this link and mark (a light on no condition takes none: never there).
fn put_light<K: PresetKind>(
    profile: &mut Profile,
    at: LightAt,
    preset: &K,
    link: Option<PresetLink>,
    was: Option<String>,
) {
    let lines = preset.light_lines(profile);
    if let Some(when) = conditions_mut(profile, at).filter(|w| !w.is_empty()) {
        when.light = lines;
        if let Some((l, w)) = K::light_slots(when) {
            (*l, *w) = (link, was);
        }
    }
}

/// The lights linked to the preset, in the profile's order.
pub fn linked_lights<K: PresetKind>(profile: &Profile, preset: &K) -> Vec<LightAt> {
    (light_places(profile).into_iter())
        .filter(|&at| {
            conditions(profile, at)
                .and_then(K::light_link)
                .is_some_and(|l| l.is(preset))
        })
        .collect()
}

/// Whether anything in the profile links the preset: an action, or a light.
pub fn is_used<K: PresetKind>(profile: &Profile, preset: &K) -> bool {
    !linked(profile, preset).is_empty() || !linked_lights(profile, preset).is_empty()
}

/// "Load preset" on a light: it takes the preset's "Press" list and stays linked to it.
pub fn link_light<K: PresetKind>(profile: &mut Profile, at: LightAt, preset: &K) {
    put_light(profile, at, preset, Some(PresetLink::of(preset)), None);
    profile.sync_shared();
}

/// "Detach" on a light: it keeps the preset's lines as its own; the preset stays.
pub fn detach_light<K: PresetKind>(profile: &mut Profile, at: LightAt) {
    if let Some((l, _)) = conditions_mut(profile, at).and_then(K::light_slots) {
        *l = None;
    }
    profile.sync_shared();
}

/// Where each preset of this kind lights a condition, by its ID, over all these (mounted) profiles: `(profile, light)`.
/// A shared light counts once, however many actions link its condition.
pub fn light_uses<'a, K: PresetKind>(
    profiles: impl IntoIterator<Item = &'a Profile>,
    store: &Store<K>,
) -> BTreeMap<PresetId, Vec<(usize, LightAt)>> {
    let mut found: BTreeMap<PresetId, Vec<(usize, LightAt)>> = BTreeMap::new();
    for (p, profile) in profiles.into_iter().enumerate() {
        for at in light_places(profile) {
            if let Some(preset) = (conditions(profile, at))
                .and_then(K::light_link)
                .and_then(|l| store.find(l))
            {
                found.entry(preset.id()).or_default().push((p, at));
            }
        }
    }
    found
}

/// The names beside this kind's links as their presets are called now: after a rename, which touched only the
/// preset's file (DESIGN.md "Presets by ID"), so what's shown follows. In memory only: not an edit (only the ID counts,
/// [`PresetLink`]'s `==`), the file takes the name at its next save.
pub fn refresh_names<K: PresetKind>(profile: &mut Profile, store: &Store<K>) {
    for action in profile.stacks.iter_mut().flat_map(|s| &mut s.actions) {
        if let Some((Some(link), _)) = K::slots(action)
            && let Some(preset) = store.find(link)
            && link.name != preset.name()
        {
            link.name = preset.name().to_string();
        }
    }
    // The lights' links too, a linked action's copy of its shared condition's included.
    let Profile { stacks, shared, .. } = profile;
    let lists = (stacks.iter_mut())
        .flat_map(|s| std::iter::once(&mut s.when).chain(s.actions.iter_mut().map(|a| &mut a.when)))
        .chain(shared.iter_mut().map(|c| &mut c.when));
    for when in lists {
        if let Some((Some(link), _)) = K::light_slots(when)
            && let Some(preset) = store.find(link)
            && link.name != preset.name()
        {
            link.name = preset.name().to_string();
        }
    }
}

/// Where each preset of this kind is used, by its ID, over all these (mounted) profiles: "used by 3 buttons in 2
/// profiles". A link to a preset that isn't here isn't counted (it's missing: said elsewhere).
pub fn uses<'a, K: PresetKind>(
    profiles: impl IntoIterator<Item = &'a Profile>,
    store: &Store<K>,
) -> BTreeMap<PresetId, Vec<Place>> {
    let mut found: BTreeMap<PresetId, Vec<Place>> = BTreeMap::new();
    for (p, profile) in profiles.into_iter().enumerate() {
        for (s, stack) in profile.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                if let Some(preset) = K::link(action).and_then(|l| store.find(l)) {
                    found.entry(preset.id()).or_default().push((p, s, a));
                }
            }
        }
    }
    found
}

/// "Save as preset": the `a`-th action of the `s`-th stack as a new preset `id` named `name` (a new ID, from
/// [`new_id`]: the editor makes it, so its own copy links it at once; the file is the caller's to write); the action
/// is linked to it.
pub fn save_as<K: PresetKind>(
    profile: &mut Profile,
    s: usize,
    a: usize,
    id: PresetId,
    name: &str,
    store: &Store<K>,
) -> Result<K, PresetError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PresetError::NoName);
    }
    if !store.name_free(name, None) {
        return Err(PresetError::NameTaken);
    }
    let preset = K::from_action(profile, s, a, id, name)?;
    link(profile, s, a, &preset);
    Ok(preset)
}

/// "Load preset": the action takes the preset's content and stays linked to it.
pub fn link<K: PresetKind>(profile: &mut Profile, s: usize, a: usize, preset: &K) {
    if let Some((l, was)) = slots::<K>(profile, s, a) {
        *l = Some(PresetLink::of(preset));
        *was = None;
        preset.put(profile, s, a);
    }
}

/// "Detach": the action keeps the preset's content as its own; the preset stays.
pub fn detach<K: PresetKind>(profile: &mut Profile, s: usize, a: usize) {
    if let Some((l, _)) = slots::<K>(profile, s, a) {
        *l = None;
        K::unlinked(&mut profile.stacks[s].actions[a]);
    }
}

/// Every action and light linked to the preset detached, its content kept (the CLI's `preset copy`). Returns how many.
pub fn detach_all<K: PresetKind>(profile: &mut Profile, preset: &K) -> usize {
    let found = linked(profile, preset);
    for &(s, a) in &found {
        detach::<K>(profile, s, a);
    }
    let lights = linked_lights(profile, preset);
    for &at in &lights {
        if let Some((l, _)) = conditions_mut(profile, at).and_then(K::light_slots) {
            *l = None;
        }
    }
    profile.sync_shared();
    found.len() + lights.len()
}

/// A preset edited (its file written by the caller): every action and light of this profile linked to it gets the new
/// content (a light, its "Press" list).
/// Run on every profile using it. Returns how many.
pub fn update<K: PresetKind>(profile: &mut Profile, preset: &K) -> usize {
    let found = linked(profile, preset);
    for &(s, a) in &found {
        preset.put(profile, s, a);
        if let Some((Some(l), _)) = slots::<K>(profile, s, a) {
            l.name = preset.name().to_string();
        }
    }
    // A light takes only the "Press" list (its toggle and "Press again" ignored: DESIGN.md "A condition's light").
    let lights = linked_lights(profile, preset);
    for &at in &lights {
        put_light(profile, at, preset, Some(PresetLink::of(preset)), None);
    }
    profile.sync_shared();
    found.len() + lights.len()
}

/// A preset deleted: every action and light linked to it keeps its content as its own copy, marked with the
/// preset's name ("copied from deleted preset", a label only). Run on every profile using it before its file goes, so
/// none is left pointing at nothing (a link that comes back anyway mounts from the archive). Returns how many.
pub fn delete<K: PresetKind>(profile: &mut Profile, preset: &K) -> usize {
    let found = linked(profile, preset);
    for &(s, a) in &found {
        if let Some((l, was)) = slots::<K>(profile, s, a) {
            *l = None;
            *was = Some(preset.name().to_string());
            K::unlinked(&mut profile.stacks[s].actions[a]);
        }
    }
    let lights = linked_lights(profile, preset);
    for &at in &lights {
        if let Some((l, was)) = conditions_mut(profile, at).and_then(K::light_slots) {
            *l = None;
            *was = Some(preset.name().to_string());
        }
    }
    profile.sync_shared();
    found.len() + lights.len()
}

#[cfg(test)]
mod tests;
