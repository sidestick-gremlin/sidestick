//! File → model: the modes, the stacks and their inputs and conditions.

use std::sync::Arc;
use std::time::Duration;

use uuid::Uuid;

use super::actions::{convert_action, led_show, led_state, led_target};
use super::ids::{Kind, parse_id};
use super::macros::macro_steps;
use super::{
    FileCondition, FileGameState, FileInput, FileIs, FileMergeHow, FileMode, FileProfile, FileRange,
};
use crate::condition::{Condition, Conditions, Gone, Reads, Test};
use crate::config::FileAxis;
use crate::game::{GameInputs, game_inputs};
use crate::input::{Control, DeviceId, InputRef};
use crate::led::{LedId, LedSequence, LedStep};
use crate::macros::Macro;
use crate::profile::{
    DEFAULT_MODE_NAME, GameState, ItemId, LedGroup, Merge, MergeHow, Mode, ModeId, ModeLed,
    Profile, ProfileDevice, Stack, ZoneName, merge_input, zone_input,
};
use crate::shared::SharedCondition;
use crate::stepped::{SteppedAxis, stepped_input};

/// Exactly one of axis / button / hat.
pub(super) fn control(
    axis: Option<FileAxis>,
    button: Option<u16>,
    hat: Option<u8>,
) -> Option<Control> {
    match (axis, button, hat) {
        (Some(a), None, None) => Some(Control::Axis(a.into())),
        (None, Some(b), None) => Some(Control::Button(b)),
        (None, None, Some(h)) => Some(Control::Hat(h)),
        _ => None,
    }
}

/// Converts what it can, and pushes a message for everything it can't. Broken stacks and actions are left
/// out of the result, which is only used if there are no problems at all.
/// Mode IDs → places; the default mode is `m0`.
pub(super) type ModeIds = std::collections::HashMap<ItemId, ModeId>;

/// The modes of the file: IDs and names checked, parents resolved, no loops (EDGE_CASES: a tree).
/// `configs`: the game states' own, only to say so when a mode names one as its parent (they come next,
/// [`convert_game_states`]).
pub(super) fn convert_modes(
    file: &[FileMode],
    configs: &[FileGameState],
    problems: &mut Vec<String>,
) -> (Vec<Mode>, ModeIds) {
    let mut ids = ModeIds::new();
    ids.insert(ItemId::DEFAULT_MODE, ModeId::DEFAULT);
    let mut names: Vec<String> = Vec::new();
    let mut modes: Vec<Mode> = Vec::new();
    for (i, m) in file.iter().enumerate() {
        let at = format!("mode {} (\"{}\")", i + 1, m.name);
        let key = m.name.trim().to_lowercase();
        if key.is_empty() {
            problems.push(format!("mode {}: needs a name", i + 1));
        } else if key == DEFAULT_MODE_NAME.to_lowercase() {
            problems.push(format!(
                "mode {}: \"{DEFAULT_MODE_NAME}\" is the built-in default mode, pick another name",
                i + 1
            ));
        } else if names.contains(&key) {
            problems.push(format!("{at}: the name is used twice"));
        }
        names.push(key);
        let id = match parse_id(Kind::Mode, &m.id) {
            Ok(ItemId::DEFAULT_MODE) => {
                problems.push(format!("{at}: \"m0\" is the default mode's ID"));
                ItemId::DEFAULT_MODE
            }
            Ok(id) => {
                if ids.insert(id, ModeId(i + 1)).is_some() {
                    problems.push(format!("{at}: the ID \"{}\" is used twice", m.id));
                }
                id
            }
            Err(p) => {
                problems.push(format!("{at}: {p}"));
                ItemId::DEFAULT_MODE
            }
        };
        let color = m.color.as_ref().and_then(|c| {
            c.parse()
                .map_err(|e| problems.push(format!("{at}: {e}")))
                .ok()
        });
        modes.push(Mode {
            id,
            name: m.name.clone(),
            parent: ModeId::DEFAULT, // resolved below, once every ID is known
            color,
        });
    }
    for (i, m) in file.iter().enumerate() {
        if let Some(p) = &m.parent {
            match mode_by_id(&ids, p) {
                Ok(parent) => modes[i].parent = parent,
                // A game state's config has no children: flat, picked by the game.
                Err(_)
                    if parse_id(Kind::Mode, p).is_ok_and(|id| {
                        (configs.iter()).any(|g| parse_id(Kind::Mode, &g.id).ok() == Some(id))
                    }) =>
                {
                    problems.push(format!(
                        "mode {} (\"{}\"): parent \"{p}\" is a game state, which has no modes under it",
                        i + 1,
                        m.name
                    ));
                }
                Err(e) => problems.push(format!("mode {} (\"{}\"): parent {e}", i + 1, m.name)),
            }
        }
    }
    // Every mode must lead back to the default one.
    for (i, m) in modes.iter().enumerate() {
        let mut current = m.parent;
        let mut steps = 0;
        while current != ModeId::DEFAULT && steps <= modes.len() {
            if current == ModeId(i + 1) {
                problems.push(format!(
                    "mode {} (\"{}\"): its parents loop back to it",
                    i + 1,
                    m.name
                ));
                break;
            }
            current = modes
                .get(current.0 - 1)
                .map_or(ModeId::DEFAULT, |p| p.parent);
            steps += 1;
        }
    }
    (modes, ids)
}

/// The game states' configs of the file (IDEAS.md "The game state layer"): IDs and names checked (a name used by a
/// mode of the tree is refused too: "mode is active" lists both), numbered apart ([`ModeId::game_state`]) and added to
/// `ids`. What each is used for comes later, once the games are known ([`convert_used_for`]).
pub(super) fn convert_game_states(
    file: &[FileGameState],
    modes: &[Mode],
    ids: &mut ModeIds,
    problems: &mut Vec<String>,
) -> Vec<GameState> {
    let mut names: Vec<String> = (modes.iter())
        .map(|m| m.name.trim().to_lowercase())
        .collect();
    let mut states = Vec::new();
    for (i, g) in file.iter().enumerate() {
        let at = format!("game state {} (\"{}\")", i + 1, g.name);
        let key = g.name.trim().to_lowercase();
        if key.is_empty() {
            problems.push(format!("game state {}: needs a name", i + 1));
        } else if key == DEFAULT_MODE_NAME.to_lowercase() || names.contains(&key) {
            problems.push(format!(
                "{at}: the name is a mode's or another game state's"
            ));
        }
        names.push(key);
        let id = match parse_id(Kind::Mode, &g.id) {
            Ok(ItemId::DEFAULT_MODE) => {
                problems.push(format!("{at}: \"m0\" is the default mode's ID"));
                ItemId::DEFAULT_MODE
            }
            Ok(id) => {
                if ids.insert(id, ModeId::game_state(i)).is_some() {
                    problems.push(format!("{at}: the ID \"{}\" is used twice", g.id));
                }
                id
            }
            Err(p) => {
                problems.push(format!("{at}: {p}"));
                ItemId::DEFAULT_MODE
            }
        };
        let color = g.color.as_ref().and_then(|c| {
            c.parse()
                .map_err(|e| problems.push(format!("{at}: {e}")))
                .ok()
        });
        states.push(GameState {
            mode: Mode {
                id,
                name: g.name.clone(),
                parent: ModeId::DEFAULT,
                color,
            },
            used_for: Vec::new(),
        });
    }
    states
}

/// What each config is used for: rows of a game's states' values, numbered as any game input the profile reads.
/// A row that could never be told (no value, `state` with a table, a table without values) is a problem, never a
/// row that always matches.
fn convert_used_for(
    file: &[FileGameState],
    states: &mut [GameState],
    games: &Games,
    problems: &mut Vec<String>,
) {
    for (g, state) in file.iter().zip(states.iter_mut()) {
        for (n, u) in g.used_for.iter().enumerate() {
            let at = format!("game state \"{}\", used for {}", g.name, n + 1);
            let values: Vec<(&str, &str)> = match (&u.state, &u.is) {
                (Some(s), FileIs::One(is)) => vec![(s.as_str(), is.as_str())],
                (None, FileIs::All(all)) => (all.iter())
                    .map(|(s, is)| (s.as_str(), is.as_str()))
                    .collect(),
                (None, FileIs::One(_)) => {
                    problems.push(format!(
                        "{at}: `is` names a value: needs `state` too (or `is = {{ state = \"value\", … }}`)"
                    ));
                    continue;
                }
                (Some(_), FileIs::All(_)) => {
                    problems.push(format!(
                        "{at}: `is` is a table of states' values: no `state` beside it"
                    ));
                    continue;
                }
            };
            if values.is_empty() {
                problems.push(format!("{at}: needs at least one state's value"));
                continue;
            }
            if u.game.trim().is_empty()
                || (values.iter()).any(|(s, is)| s.trim().is_empty() || is.trim().is_empty())
            {
                problems.push(format!("{at}: needs `game`, a state and its value"));
                continue;
            }
            let mut row: Vec<InputRef> = (values.iter())
                .map(|(s, is)| games.with(&u.game, |x| x.state(s, is)))
                .collect();
            row.sort();
            row.dedup();
            if !state.used_for.contains(&row) {
                state.used_for.push(row);
            }
        }
    }
}

/// A mode by its ID (`"m2"`; `"m0"` for the default mode).
pub(super) fn mode_by_id(ids: &ModeIds, text: &str) -> Result<ModeId, String> {
    let id = parse_id(Kind::Mode, text)?;
    ids.get(&id)
        .copied()
        .ok_or_else(|| format!("\"{text}\" isn't a mode (no [[mode]] with that ID)"))
}

pub(super) fn convert(
    file: FileProfile,
    problems: &mut Vec<String>,
    seeds: &[GameInputs],
) -> Profile {
    let next_id = file.profile.next_id;
    let (modes, mut mode_ids) = convert_modes(&file.mode, &file.game_state, problems);
    let mut game_states = convert_game_states(&file.game_state, &modes, &mut mode_ids, problems);
    let mut device_list: Vec<ProfileDevice> = Vec::new();
    for d in &file.device {
        let id = DeviceId(d.id);
        if id.is_game() {
            problems.push(format!("device {}: {GAME_ID}", d.id));
        } else if device_list.iter().any(|l| l.id == id) {
            problems.push(format!("device {}: listed twice", d.id));
        } else {
            device_list.push(ProfileDevice {
                id,
                optional: d.optional,
                mapped_by_hand: d.mapped_by_hand,
            });
        }
    }
    let start_mode = match &file.profile.start_mode {
        None => ModeId::DEFAULT,
        Some(name) => mode_by_id(&mode_ids, name).unwrap_or_else(|p| {
            problems.push(format!("start_mode: {p}"));
            ModeId::DEFAULT
        }),
    };
    if start_mode.is_game_state() {
        problems.push("start_mode: a game state is picked by the game, never a start mode".into());
    }
    // Zones are found by their zone actions, in the order they first appear, so a stack can read a zone defined
    // further down. One zone is one ID and one name, in every mode it lives in (Z11 b, c).
    let mut zones: Vec<ZoneName> = Vec::new();
    for zone in file
        .stack
        .iter()
        .flat_map(|s| &s.action)
        .filter_map(|a| a.zone.as_ref())
    {
        let at = format!("zone \"{}\"", zone.name);
        let id = match parse_id(Kind::Zone, &zone.id) {
            Ok(id) => id,
            Err(p) => {
                problems.push(format!("{at}: {p}"));
                continue;
            }
        };
        match zones.iter().find(|z| z.id == id) {
            Some(z) if !same_zone(&z.name, &zone.name) => problems.push(format!(
                "{at}: its ID \"{}\" is zone \"{}\"'s (one zone, one name in every mode)",
                zone.id, z.name
            )),
            Some(z) if z.unit != zone.unit => problems.push(format!(
                "{at}: one zone, one unit in every mode (\"{}\" and \"{}\")",
                z.unit.as_deref().unwrap_or("none"),
                zone.unit.as_deref().unwrap_or("none")
            )),
            Some(_) => {}
            None => {
                if zone.name.trim().is_empty() {
                    problems.push(format!("zone \"{}\": needs a name", zone.id));
                } else if zones.iter().any(|z| same_zone(&z.name, &zone.name)) {
                    problems.push(format!("{at}: the name is used twice (another ID)"));
                }
                zones.push(ZoneName {
                    id,
                    name: zone.name.clone(),
                    unit: zone.unit.clone(),
                });
            }
        }
    }
    // Hand-written `[[macro]]` sections (still read; DESIGN.md "Macros, as built"), before the stacks that start them
    // (by name, so a macro can be defined anywhere in the file): each button using one gets its own copy.
    let mut macros: Vec<(String, Macro)> = Vec::new();
    for (i, m) in file.macros.iter().enumerate() {
        let at = format!("macro {} (\"{}\")", i + 1, m.name);
        if m.name.trim().is_empty() {
            problems.push(format!("macro {}: needs a name", i + 1));
        } else if macros.iter().any(|(x, _)| same_zone(x, &m.name)) {
            problems.push(format!("{at}: the name is used twice"));
        }
        match macro_steps(&m.steps) {
            Ok(steps) => macros.push((m.name.clone(), steps)),
            Err(found) => {
                problems.extend(found.iter().map(|p| format!("{at}, {p}")));
                macros.push((m.name.clone(), Macro::default()));
            }
        }
    }
    // LED sequences (step 4), by name, before the stacks and modes that show them.
    let mut led_sequences: Vec<Arc<LedSequence>> = Vec::new();
    for (i, s) in file.led_sequences.iter().enumerate() {
        let at = format!("led_sequence {} (\"{}\")", i + 1, s.name);
        if s.name.trim().is_empty() {
            problems.push(format!("led_sequence {}: needs a name", i + 1));
        } else if led_sequences.iter().any(|x| same_zone(&x.name, &s.name)) {
            problems.push(format!("{at}: the name is used twice"));
        }
        if s.steps.is_empty() {
            problems.push(format!("{at}: no steps"));
        }
        let mut steps = Vec::new();
        for (j, step) in s.steps.iter().enumerate() {
            let last = j + 1 == s.steps.len();
            let show = step.color.parse().and_then(|c| {
                let blink = super::actions::blink(step.blink, step.blink_ms)?;
                led_state(c, blink, step.blink_off.as_deref())
            });
            let length = match (step.ms, last) {
                (Some(_), true) => Err("the last step stays: no `ms`".to_string()),
                (None, false) => {
                    Err("needs `ms` (how long it lasts; only the last step stays)".to_string())
                }
                (Some(ms), false) => crate::limits::check("ms", ms, &crate::limits::LED_WAIT_MS)
                    .map(|ms| Some(Duration::from_millis(ms))),
                (None, true) => Ok(None),
            };
            match (show, length) {
                (Ok(show), Ok(length)) => steps.push(LedStep { show, length }),
                (Err(p), _) | (_, Err(p)) => problems.push(format!("{at}, step {}: {p}", j + 1)),
            }
        }
        led_sequences.push(Arc::new(LedSequence {
            name: s.name.clone(),
            steps,
        }));
    }
    // LED groups (DESIGN.md "The LED canvas", point 5), by their IDs, before the stacks and modes that set
    // them; an LED in one group at most.
    let mut led_groups: Vec<LedGroup> = Vec::new();
    for (i, g) in file.led_groups.iter().enumerate() {
        let at = format!("led_group {} (\"{}\")", i + 1, g.name);
        let id = parse_id(Kind::Group, &g.id).unwrap_or_else(|p| {
            problems.push(format!("{at}: {p}"));
            ItemId::default()
        });
        let device = DeviceId(g.device);
        if g.name.trim().is_empty() {
            problems.push(format!("led_group {}: needs a name", i + 1));
        } else if led_groups
            .iter()
            .any(|x| x.device == device && same_zone(&x.name, &g.name))
        {
            problems.push(format!("{at}: the name is used twice on its device"));
        }
        let origin = g.copied_from.as_deref().and_then(|o| {
            parse_id(Kind::Group, o)
                .map_err(|p| problems.push(format!("{at}, copied_from: {p}")))
                .ok()
        });
        let mut leds: Vec<LedId> = Vec::new();
        for l in &g.leds {
            match LedId::parse_whole(l) {
                Ok(led) if leds.contains(&led) => {
                    problems.push(format!("{at}: {l} is listed twice"))
                }
                Ok(led) => {
                    if let Some(other) =
                        (led_groups.iter()).find(|o| o.device == device && o.leds.contains(&led))
                    {
                        problems.push(format!(
                            "{at}: {l} is in group \"{}\" already (an LED is in one group at most)",
                            other.name
                        ));
                    }
                    leds.push(led);
                }
                Err(p) => problems.push(format!("{at}: {p}")),
            }
        }
        led_groups.push(LedGroup {
            id,
            name: g.name.clone(),
            device,
            leds,
            origin,
            mounted: false,
        });
    }
    // The devices whose groups are this profile's own copy: listed, or with a group here.
    let own_led_groups: std::collections::BTreeSet<DeviceId> = (file.profile.own_led_groups.iter())
        .map(|&d| DeviceId(d))
        .chain(led_groups.iter().map(|g| g.device))
        .collect();
    let led_target_groups = super::actions::LedGroups {
        list: &led_groups,
        own: &own_led_groups,
        all_leds: false,
    };
    // The axes moved by steps (DESIGN.md "Encoder to axis"), before the merges: one can be a merge's source.
    let stepped_ids: Vec<ItemId> = (file.stepped.iter().enumerate())
        .map(|(i, a)| {
            parse_id(Kind::Stepped, &a.id).unwrap_or_else(|p| {
                problems.push(format!("stepped axis {} (\"{}\"): {p}", i + 1, a.name));
                ItemId::default()
            })
        })
        .collect();
    let mut stepped: Vec<SteppedAxis> = Vec::new();
    for (i, a) in file.stepped.iter().enumerate() {
        let at = format!("stepped axis {} (\"{}\")", i + 1, a.name);
        if a.name.trim().is_empty() {
            problems.push(format!("stepped axis {}: needs a name", i + 1));
        } else if (file.stepped[..i].iter()).any(|n| same_zone(&n.name, &a.name)) {
            problems.push(format!("{at}: the name is used twice"));
        }
        if !crate::stepped::CLICKS.contains(&a.clicks) {
            problems.push(format!(
                "{at}: `clicks` from end to end, {} to {}",
                crate::stepped::CLICKS.start(),
                crate::stepped::CLICKS.end()
            ));
        }
        let mut button = |what: &str, f: &FileInput| {
            let made_here = f.zone.is_some() || f.merge.is_some() || f.stepped_axis.is_some();
            if made_here || names_a_game(game_fields!(f)) {
                problems.push(format!("{at}, {what}: a device's button only"));
                return None;
            }
            match input_ref(f.device, None, None, (f.axis, f.button, f.hat), &[], &[]) {
                Ok(input) if crate::stepped::steps(input) => Some(input),
                Ok(_) => {
                    problems.push(format!("{at}, {what}: needs a button"));
                    None
                }
                Err(p) => {
                    problems.push(format!("{at}, {what}: {p}"));
                    None
                }
            }
        };
        let (up, down) = (button("up", &a.up), button("down", &a.down));
        let reset = a.reset.as_ref().and_then(|r| button("reset", r));
        let modes = mode_switches(&at, &a.modes, &mode_ids, problems);
        let (Some(up), Some(down)) = (up, down) else {
            // Refused above: the file doesn't load.
            continue;
        };
        let axis = SteppedAxis {
            id: stepped_ids[i],
            name: a.name.clone(),
            up,
            down,
            reset,
            clicks: a.clicks,
            modes,
        };
        let taken = |b: &InputRef| stepped.iter().any(|o| o.buttons().any(|x| x == *b));
        if axis.buttons().any(|b| taken(&b)) {
            problems.push(format!("{at}: a button moves one axis only"));
        }
        if up == down || reset.is_some_and(|r| r == up || r == down) {
            problems.push(format!("{at}: up, down and reset are different buttons"));
        }
        stepped.push(axis);
    }
    // Merges (T2): two axes each, a device's or a stepped one, read by their IDs like zones.
    let merge_ids: Vec<ItemId> = file
        .merges
        .iter()
        .enumerate()
        .map(|(i, m)| {
            parse_id(Kind::Merge, &m.id).unwrap_or_else(|p| {
                problems.push(format!("merge {} (\"{}\"): {p}", i + 1, m.name));
                ItemId::default()
            })
        })
        .collect();
    let mut merges: Vec<Merge> = Vec::new();
    // "Both added" ones: read whole, taken out once the profile is (T18).
    let mut added: Vec<usize> = Vec::new();
    for (i, m) in file.merges.iter().enumerate() {
        let at = format!("merge {} (\"{}\")", i + 1, m.name);
        if m.name.trim().is_empty() {
            problems.push(format!("merge {}: needs a name", i + 1));
        } else if file.merges[..i].iter().any(|n| same_zone(&n.name, &m.name)) {
            problems.push(format!("{at}: the name is used twice"));
        }
        if merge_ids[..i].contains(&merge_ids[i]) && merge_ids[i] != ItemId::default() {
            problems.push(format!("{at}: the ID \"{}\" is used twice", m.id));
        }
        let mut from = Vec::new();
        for (j, f) in m.from.iter().enumerate() {
            if f.zone.is_some() || f.merge.is_some() || names_a_game(game_fields!(f)) {
                problems.push(format!(
                    "{at}, source {}: a merge reads device or stepped axes only (no zone, merge or game input)",
                    j + 1
                ));
                continue;
            }
            let read = stepped_ref(f, &stepped_ids).unwrap_or_else(|| {
                input_ref(f.device, None, None, (f.axis, f.button, f.hat), &[], &[])
            });
            match read {
                Ok(input) if matches!(input.control, Control::Axis(_)) => from.push(input),
                Ok(_) => problems.push(format!("{at}, source {}: needs an axis", j + 1)),
                Err(p) => problems.push(format!("{at}, source {}: {p}", j + 1)),
            }
        }
        let [a, b] = from[..] else {
            if from.len() == m.from.len() {
                problems.push(format!("{at}: `from` lists two axes"));
            }
            continue;
        };
        if a == b {
            problems.push(format!("{at}: its two axes are the same"));
        }
        let switches = mode_switches(&at, &m.modes, &mode_ids, problems);
        if matches!(m.how, FileMergeHow::Sum) {
            added.push(merges.len());
        }
        merges.push(Merge {
            id: merge_ids[i],
            modes: switches,
            name: m.name.clone(),
            from: [a, b],
            how: match m.how {
                FileMergeHow::Sum | FileMergeHow::Max => MergeHow::Max,
                FileMergeHow::CenterSplit => MergeHow::CenterSplit,
            },
            one_sided: matches!(m.range, Some(FileRange::OneSided)),
        });
    }
    // The presets' shared conditions, before the stacks: their actions link to them by ID.
    let games = Games::seeded(seeds);
    // The names of the user's it carries, numbered first, in their order (this PC's, seeded, win).
    for (i, t) in (1..).zip(&file.typed) {
        let at = format!("typed name {i}");
        let Some(game) = t.game.as_deref().filter(|g| !g.trim().is_empty()) else {
            problems.push(format!("{at}: its `game` is needed"));
            continue;
        };
        match t.read(&at) {
            Ok(t) => games.with(game, |inputs| {
                if inputs.typed.iter().any(|x| x.def.name == t.name && !x.here) {
                    problems.push(format!("{at}: \"{}\" twice", t.name));
                } else {
                    inputs.add_typed(&t, false);
                }
            }),
            Err(e) => problems.push(e),
        }
    }
    for (i, v) in (1..).zip(&file.value) {
        let at = format!("value {i}");
        let Some(game) = v.game.as_deref().filter(|g| !g.trim().is_empty()) else {
            problems.push(format!("{at}: its `game` is needed"));
            continue;
        };
        let read = v.read(&at).and_then(|v| match v.not_ready(true) {
            None => Ok(v),
            Some(why) => Err(format!("{at} \"{}\": {why:?}", v.name)),
        });
        match read {
            Ok(v) => games.with(game, |inputs| {
                let twice = (inputs.own(&v.name)).is_some_and(|o| o.carried);
                if twice {
                    problems.push(format!("{at}: \"{}\" twice", v.name));
                } else {
                    inputs.add_own(&v, false);
                }
            }),
            Err(e) => problems.push(e),
        }
    }
    convert_used_for(&file.game_state, &mut game_states, &games, problems);
    // `[[game]]`: an add-on the profile uses, a member listed as a device is (by its game device's ID).
    for g in &file.game {
        let id = DeviceId::game(&g.name);
        if g.name.trim().is_empty() {
            problems.push("[[game]]: a name is needed".into());
        } else if device_list.iter().any(|l| l.id == id) {
            problems.push(format!("game \"{}\": listed twice", g.name));
        } else {
            games.with(&g.name, |_| ());
            device_list.push(ProfileDevice {
                id,
                optional: g.optional,
                mapped_by_hand: false,
            });
        }
    }
    let mut shared: Vec<SharedCondition> = Vec::new();
    for (i, f) in file.shared.iter().enumerate() {
        let at = format!("shared condition {}", i + 1);
        let id = match parse_id(Kind::Shared, &f.id) {
            Ok(id) => id,
            Err(p) => {
                problems.push(format!("{at}: {p}"));
                continue;
            }
        };
        if shared.iter().any(|s| s.id == id) {
            problems.push(format!("{at}: the ID \"{}\" is used twice", f.id));
        }
        let when = convert_conditions(&f.when, &f.when_any, &zones, &merge_ids, &games)
            .and_then(|w| with_light(w, super::file_light!(f), &led_sequences, led_target_groups));
        match when {
            Ok(when) if when.is_empty() => {
                problems.push(format!("{at}: needs `when` or `when_any`"));
            }
            Ok(when) => shared.push(SharedCondition {
                id,
                preset: f.preset.as_ref().and_then(super::FileLink::to_link),
                when,
            }),
            Err(p) => problems.push(format!("{at}: {p}")),
        }
    }
    let mut stacks = Vec::new();
    for (s, file_stack) in file.stack.into_iter().enumerate() {
        let from = &file_stack.from;
        let other = from.device.is_some()
            || from.zone.is_some()
            || from.merge.is_some()
            || from.stepped_axis.is_some()
            || from.axis.is_some()
            || from.button.is_some()
            || from.hat.is_some();
        let read = game_ref(game_fields!(from), other, &games)
            .or_else(|| stepped_ref(from, &stepped_ids))
            .unwrap_or_else(|| {
                input_ref(
                    from.device,
                    from.zone.as_deref(),
                    from.merge.as_deref(),
                    (from.axis, from.button, from.hat),
                    &zones,
                    &merge_ids,
                )
            });
        let input = match read {
            Ok(input) => input,
            Err(p) => {
                problems.push(format!("stack {}: `from` {p}", s + 1));
                continue;
            }
        };
        let when = convert_conditions(
            &file_stack.when,
            &file_stack.when_any,
            &zones,
            &merge_ids,
            &games,
        )
        .and_then(|w| {
            with_light(
                w,
                super::file_light!(file_stack),
                &led_sequences,
                led_target_groups,
            )
        })
        .unwrap_or_else(|p| {
            problems.push(format!("stack {}: {p}", s + 1));
            Conditions::default()
        });
        let mode = match &file_stack.mode {
            None => ModeId::DEFAULT,
            Some(name) => mode_by_id(&mode_ids, name).unwrap_or_else(|p| {
                problems.push(format!("stack {}: mode {p}", s + 1));
                ModeId::DEFAULT
            }),
        };
        let mut actions = Vec::new();
        for (a, mut file_action) in file_stack.action.into_iter().enumerate() {
            let at = format!("stack {}, action {}", s + 1, a + 1);
            let own_when = |f: &super::FileAction| {
                let when = convert_conditions(&f.when, &f.when_any, &zones, &merge_ids, &games)?;
                with_light(
                    when,
                    super::file_light!(f),
                    &led_sequences,
                    led_target_groups,
                )
            };
            let own_screen =
                |f| super::actions::built_in_screen(f, &led_sequences, led_target_groups);
            let action = if file_action.trim.is_some() {
                super::actions::trim(file_action, input, &stepped_ids, own_when, own_screen)
            } else if file_action.is_saturation() {
                super::actions::saturation(file_action, input, &stepped_ids, own_when, own_screen)
            } else if file_action.screen.is_some() {
                super::old_screen::update(&mut file_action, input);
                super::actions::screen(file_action, &led_sequences, led_target_groups)
            } else {
                convert_action(
                    file_action,
                    &mode_ids,
                    &zones,
                    &merge_ids,
                    &games,
                    &macros,
                    &led_sequences,
                    led_target_groups,
                    &shared,
                )
            };
            match action {
                Ok(action) => {
                    // A command's add-on is the profile's as a game input's is: started, listed at the save, in "used by".
                    if let crate::profile::ActionKind::Game { command, .. } = &action.kind {
                        games.with(&command.game, |_| ());
                    }
                    // Its macro steps' and cycle rows' too (their marks read from the same games).
                    let steps: Vec<&crate::macros::Macro> = match &action.kind {
                        crate::profile::ActionKind::Macro { steps, .. } => vec![steps],
                        crate::profile::ActionKind::Cycle { rows } => {
                            rows.iter().map(|r| &r.steps).collect()
                        }
                        _ => Vec::new(),
                    };
                    for target in steps.into_iter().flat_map(crate::macros::Macro::targets) {
                        if let crate::macros::Target::Game(command, _) = target {
                            games.with(&command.game, |_| ());
                        }
                    }
                    actions.push(action)
                }
                Err(problem) => problems.push(format!("{at}: {problem}")),
            }
        }
        // One of each modifier per output, whatever their conditions (T16).
        if let Some((kind, target)) = crate::modifier::twice(&actions) {
            problems.push(format!(
                "stack {}: two {}s on {}, one at most",
                s + 1,
                kind.word(),
                crate::passthrough::axis_output_name(target)
            ));
        }
        stacks.push(Stack {
            input,
            mode,
            actions,
            when,
        });
    }
    // The modes' LED colors (DESIGN.md "LED control", step 3): the default mode's are the profile's.
    let mut mode_leds: Vec<ModeLed> = Vec::new();
    let lists = std::iter::once((ModeId::DEFAULT, "profile".to_string(), &file.profile.leds))
        .chain(
            file.mode
                .iter()
                .enumerate()
                .map(|(i, m)| (ModeId(i + 1), format!("mode \"{}\"", m.name), &m.leds)),
        )
        .chain(file.game_state.iter().enumerate().map(|(i, g)| {
            (
                ModeId::game_state(i),
                format!("game state \"{}\"", g.name),
                &g.leds,
            )
        }));
    for (mode, at, leds) in lists {
        for (n, l) in leds.iter().enumerate() {
            let target = led_target(
                l.device,
                l.led.as_deref(),
                l.group.as_deref(),
                led_target_groups,
            )
            .and_then(|target| match target {
                crate::profile::LedTarget::Led(l) => l.led.whole().map(|_| target),
                _ => Ok(target),
            });
            let show = super::actions::blink(l.blink, l.blink_ms).and_then(|blink| {
                led_show(
                    l.color.as_deref(),
                    l.sequence.as_deref(),
                    blink,
                    l.blink_off.as_deref(),
                    &led_sequences,
                )
            });
            match (target, show) {
                (Ok(target), Ok(show)) => {
                    if mode_leds
                        .iter()
                        .any(|m| m.mode == mode && m.target == target)
                    {
                        problems.push(format!("{at}, LED {}: listed twice", n + 1));
                    }
                    mode_leds.push(ModeLed { mode, target, show });
                }
                (Err(p), _) | (_, Err(p)) => problems.push(format!("{at}, LED {}: {p}", n + 1)),
            }
        }
    }
    // What its waits linked to the game read, numbered as conditions' are, the add-on's seed first when the wait is its only
    // reader (IDEAS.md "The waits on the game").
    for until in
        (stacks.iter().flat_map(|s| &s.actions)).flat_map(|a| crate::waits::action_waits(&a.kind))
    {
        if let crate::macros::UntilReads::State { game, state, is } = &until.reads {
            games.with(game, |g| g.state(state, is));
        }
    }
    let mut profile = Profile {
        name: file.profile.name,
        executables: file.profile.executables,
        modes,
        game_states,
        start_mode,
        stacks,
        zones,
        merges,
        stepped,
        mode_leds,
        led_sequences,
        led_groups,
        own_led_groups,
        games: games.into_inner(),
        device_list,
        shared,
        // This PC's calibration says it, mounted at load.
        axis_rests: Default::default(),
        lit_buttons: Default::default(),
        next_id: 0,
    };
    // One number, one thing (Z11 a): a mode and a zone can't share one either (a block copied by hand).
    let mut seen: std::collections::HashMap<ItemId, String> = std::collections::HashMap::new();
    let things = (profile
        .modes
        .iter()
        .map(|m| (m.id, format!("mode \"{}\"", m.name))))
    .chain(
        (profile.game_states.iter())
            .map(|g| (g.mode.id, format!("game state \"{}\"", g.mode.name))),
    )
    .chain(
        profile
            .merges
            .iter()
            .map(|m| (m.id, format!("merge \"{}\"", m.name))),
    )
    .chain((profile.stepped.iter()).map(|a| (a.id, format!("stepped axis \"{}\"", a.name))))
    .chain(
        profile
            .zones
            .iter()
            .map(|z| (z.id, format!("zone \"{}\"", z.name))),
    )
    .chain(
        profile
            .shared
            .iter()
            .map(|s| (s.id, "a shared condition".to_string())),
    )
    .chain(
        profile
            .led_groups
            .iter()
            .map(|g| (g.id, format!("LED group \"{}\"", g.name))),
    );
    for (id, what) in things {
        if let Some(first) = seen.insert(id, what.clone())
            && id != ItemId::default()
        {
            problems.push(format!(
                "{what} has the number {} of {first}'s ID: each needs its own (copied by hand? give it a number \
                 not used yet, from `next_id`)",
                id.0
            ));
        }
    }
    // The counter: past every ID the file holds, broken conditions' too, whatever `next_id` says.
    let used = (profile.broken_conditions().iter().map(|(_, g)| g.id))
        .chain(seen.into_keys())
        .map(|id| id.0)
        .max()
        .unwrap_or(0);
    profile.next_id = next_id.unwrap_or(0).max(used + 1);
    // A broken condition whose last name is a zone's or a merge's reads it (C14, "fixed by name").
    profile.relink();
    // A shared condition no action links (a file edited by hand) goes, as when its last link goes.
    profile.sync_shared();
    profile.settle_values();
    // As "Delete merge" does: both axes back on their own stacks, what read its zones broken (C13).
    for i in added.into_iter().rev() {
        let _ = profile.unmerge(i);
    }
    profile.settle_trims();
    profile
}

pub(super) fn same_zone(a: &str, b: &str) -> bool {
    crate::same_name(a, b)
}

/// The game devices' inputs the file names, numbered as they come ([`crate::game`]).
/// The game inputs met while converting, by add-on; numbered from its seed when one was given (the GUI's copy:
/// [`super::parse_profile_seeded`]).
#[derive(Default)]
pub(super) struct Games {
    list: std::cell::RefCell<Vec<GameInputs>>,
    seeds: Vec<GameInputs>,
}

impl Games {
    pub(super) fn seeded(seeds: &[GameInputs]) -> Self {
        Self {
            list: Default::default(),
            seeds: seeds.to_vec(),
        }
    }

    /// `signature`'s inputs, met now: its seed the first time (its names numbered first, in its order), else empty.
    pub(super) fn with<R>(&self, signature: &str, f: impl FnOnce(&mut GameInputs) -> R) -> R {
        let mut list = self.list.borrow_mut();
        if !list.iter().any(|g| g.signature == signature)
            && let Some(seed) = self.seeds.iter().find(|s| s.signature == signature)
        {
            list.push(seed.clone());
        }
        f(game_inputs(&mut list, signature))
    }

    pub(super) fn into_inner(self) -> Vec<GameInputs> {
        self.list.into_inner()
    }
}

/// A game input's fields: (game, value, state, is, number).
type GameFields<'a> = (
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

/// The game fields of a `from` or a condition.
macro_rules! game_fields {
    ($f:expr) => {
        (
            $f.game.as_deref(),
            $f.value.as_deref(),
            $f.state.as_deref(),
            $f.is.as_deref(),
            $f.number.as_deref(),
        )
    };
}
pub(super) use game_fields;

pub(super) fn names_a_game((game, value, state, is, number): GameFields<'_>) -> bool {
    game.is_some() || value.is_some() || state.is_some() || is.is_some() || number.is_some()
}

/// A game input, when the fields name one: `game` with `value`, or with `state` and `is`.
/// `other`: a device, zone, merge, axis, button or hat is there too.
pub(super) fn game_ref(
    fields: GameFields<'_>,
    other: bool,
    games: &Games,
) -> Option<Result<InputRef, String>> {
    if !names_a_game(fields) {
        return None;
    }
    let (game, value, state, is, number) = fields;
    fn named(s: Option<&str>) -> Option<&str> {
        s.filter(|s| !s.trim().is_empty())
    }
    let Some(game) = named(game) else {
        return Some(Err(
            "`value`, `number`, `state` and `is` read a game input: they need `game = \"…\"`, the game's add-on".into(),
        ));
    };
    if other {
        return Some(Err(
            "a game input is read by `game` and its name only: no device, zone, merge, \
             axis, button or hat"
                .into(),
        ));
    }
    Some(match (named(value), named(state), named(is), named(number)) {
        (Some(v), None, None, None) => Ok(games.with(game, |g| g.value(v))),
        (None, Some(s), Some(i), None) => Ok(games.with(game, |g| g.state(s, i))),
        (None, None, None, Some(n)) => Ok(games.with(game, |g| g.number(n))),
        _ => Err(
            "a game input needs `value = \"…\"` (a value with bounds), `number = \"…\"` (a number with a \
             unit) or `state = \"…\"` and `is = \"…\"` (one value of a state)"
                .into(),
        ),
    })
}

/// A switch per mode, by the modes' IDs, in their order.
fn mode_switches(
    at: &str,
    said: &std::collections::BTreeMap<String, bool>,
    mode_ids: &ModeIds,
    problems: &mut Vec<String>,
) -> Vec<(ModeId, bool)> {
    let mut switches: Vec<(ModeId, bool)> = Vec::new();
    for (name, &on) in said {
        match mode_by_id(mode_ids, name) {
            Ok(id) if switches.iter().any(|(s, _)| *s == id) => {
                problems.push(format!("{at}, modes: \"{name}\" is listed twice"))
            }
            Ok(id) => switches.push((id, on)),
            Err(p) => problems.push(format!("{at}, modes: {p}")),
        }
    }
    switches.sort_by_key(|(id, _)| id.0);
    switches
}

/// An input read from `stepped_axis`, by its ID; None: it isn't one.
fn stepped_ref(f: &FileInput, ids: &[ItemId]) -> Option<Result<InputRef, String>> {
    let text = f.stepped_axis.as_deref()?;
    let alone = f.device.is_none()
        && f.zone.is_none()
        && f.merge.is_none()
        && f.axis.is_none()
        && f.button.is_none()
        && f.hat.is_none();
    if !alone {
        return Some(Err(
            "a stepped axis is read by its ID only: no device, zone, merge, axis, button or hat"
                .into(),
        ));
    }
    Some(parse_id(Kind::Stepped, text).and_then(|id| {
        (ids.iter().position(|a| *a == id))
            .map(stepped_input)
            .ok_or_else(|| format!("no stepped axis \"{text}\" (no [[stepped_axis]] with that ID)"))
    }))
}

/// Why an ID made like a game device's is refused where a device's goes (read by name instead).
const GAME_ID: &str =
    "this ID is a game device's: read a game input with `game = \"…\"` and its name";

/// An input from `device` + one of axis, button or hat, or from `zone`, or from `merge` (by their IDs).
pub(super) fn input_ref(
    device: Option<Uuid>,
    zone: Option<&str>,
    merge: Option<&str>,
    (axis, button, hat): (Option<FileAxis>, Option<u16>, Option<u8>),
    zones: &[ZoneName],
    merges: &[ItemId],
) -> Result<InputRef, String> {
    if let Some(text) = merge {
        if device.is_some() || zone.is_some() || axis.is_some() || button.is_some() || hat.is_some()
        {
            return Err(
                "a merge is read by its ID only: no device, zone, axis, button or hat".into(),
            );
        }
        let id = parse_id(Kind::Merge, text)?;
        return merges
            .iter()
            .position(|m| *m == id)
            .map(merge_input)
            .ok_or_else(|| format!("no merge \"{text}\" (no [[merge]] with that ID)"));
    }
    match (device, zone) {
        (Some(device), None) => {
            if DeviceId(device).is_game() {
                return Err(GAME_ID.into());
            }
            let control =
                control(axis, button, hat).ok_or("needs exactly one of axis, button or hat")?;
            Ok(InputRef {
                device: DeviceId(device),
                control,
            })
        }
        (None, Some(text)) => {
            if axis.is_some() || button.is_some() || hat.is_some() {
                return Err("a zone is read by its ID only: no axis, button or hat".into());
            }
            let id = parse_id(Kind::Zone, text)?;
            zones
                .iter()
                .position(|z| z.id == id)
                .map(zone_input)
                .ok_or_else(|| {
                    format!(
                        "no zone \"{text}\" (a zone is defined on an axis: `zone = {{ id = …, name = …, in = […] }}`)"
                    )
                })
        }
        (Some(_), Some(_)) => Err("has `device` or `zone`, not both".into()),
        (None, None) => {
            Err("needs `device` (and an axis, button or hat), `zone` or `merge`".into())
        }
    }
}

/// A condition reading only a zone whose ID isn't in the profile: a broken one (C13), loaded and listed by go /
/// no-go, not an error; `was` is the name it last had (C14). Anything else wrong is still an error.
fn gone(c: &FileCondition, zones: &[ZoneName]) -> Option<Gone> {
    if c.device.is_some() || c.axis.is_some() || c.button.is_some() || c.hat.is_some() {
        return None;
    }
    let text = c.zone.as_ref()?;
    let id = parse_id(Kind::Zone, text).ok()?;
    (!zones.iter().any(|z| z.id == id)).then(|| Gone {
        id,
        name: c.was.clone().unwrap_or_else(|| text.clone()),
    })
}

/// Why a condition reading an axis range (`in`) or a merge is refused (zones only, a range is
/// always a zone, seen on its axis). Files written before that load no more: the message says what to do.
const READ_A_ZONE: &str = "a condition reads an axis through one of its zones, never a range: give the axis a \
     zone (`zone = { id = …, name = …, in = [low, high] }` in its stack) and read it with `{ zone = \"…\" }`";

/// `when` (ALL) or `when_any` (ANY), not both.
pub(super) fn convert_conditions(
    when: &[FileCondition],
    when_any: &[FileCondition],
    zones: &[ZoneName],
    merges: &[ItemId],
    games: &Games,
) -> Result<Conditions, String> {
    if !when.is_empty() && !when_any.is_empty() {
        return Err("use `when` (all of them) or `when_any` (any of them), not both".into());
    }
    let any = !when_any.is_empty();
    let mut list = Vec::new();
    for (i, c) in when.iter().chain(when_any).enumerate() {
        let at = format!("condition {}", i + 1);
        if c.range.is_some() || c.merge.is_some() {
            return Err(format!("{at}: {READ_A_ZONE}"));
        }
        let (input, control) = match gone(c, zones) {
            // A zone not in the profile: broken, read as off (C13).
            Some(gone) => (Reads::Gone(gone), Control::Button(1)),
            None => {
                let other = c.device.is_some()
                    || c.zone.is_some()
                    || c.axis.is_some()
                    || c.button.is_some()
                    || c.hat.is_some();
                let input = game_ref(game_fields!(c), other, games)
                    .unwrap_or_else(|| {
                        input_ref(
                            c.device,
                            c.zone.as_deref(),
                            None,
                            (c.axis, c.button, c.hat),
                            zones,
                            merges,
                        )
                    })
                    .map_err(|p| format!("{at}: {p}"))?;
                (Reads::Input(input), input.control)
            }
        };
        let test = match (control, c.direction) {
            (Control::Button(_), None) => Test::Held,
            (Control::Hat(_), Some(d)) => Test::Toward(d.into()),
            (Control::Axis(_) | Control::Value(_) | Control::Number(_) | Control::Clicks(_), _) => {
                return Err(format!("{at}: {READ_A_ZONE}"));
            }
            (Control::Hat(_), None) => {
                return Err(format!(
                    "{at}: a hat condition needs `direction = \"up\"` (\"right\", \"down\", \"left\")"
                ));
            }
            (Control::Button(_), Some(_)) => {
                return Err(format!("{at}: `direction` only applies to a hat"));
            }
        };
        list.push(Condition {
            input,
            test,
            not: c.not,
        });
    }
    Ok(Conditions {
        any,
        list,
        light: Vec::new(),
        light_preset: None,
        light_was_preset: None,
    })
}

/// A condition list's light (DESIGN.md "A condition's light"): `light = [ … ]` beside its `when` / `when_any`, lines as
/// an LED action's `leds`. Never on no condition (the last condition gone takes it).
pub(super) fn with_light(
    mut when: Conditions,
    light: super::FileLight<'_>,
    sequences: &[Arc<LedSequence>],
    groups: super::actions::LedGroups<'_>,
) -> Result<Conditions, String> {
    let lines = light.lines.filter(|l| !l.is_empty());
    // Linked to an LED preset (presets linked as a button's): its lines are the preset's "Press" list, mounted at load.
    let preset = match light.preset {
        None => None,
        Some(_) if lines.is_some() || light.was.is_some() => {
            return Err(
                "`light_preset` is the light's lines: no `light` or `light_was_preset` beside it"
                    .into(),
            );
        }
        Some(l) => Some(l.to_link().ok_or("`light_preset` names an LED preset")?),
    };
    if light.was.is_some() && lines.is_none() {
        return Err("`light_was_preset` marks a light's own lines: it needs `light`".into());
    }
    if lines.is_none() && preset.is_none() {
        return Ok(when);
    }
    if when.is_empty() {
        return Err(
            "a `light` lights while its conditions hold: it needs `when` or `when_any`".into(),
        );
    }
    if let Some(lines) = lines {
        when.light = super::actions::led_lines(lines, sequences, groups)
            .map_err(|p| format!("light: {p}"))?;
    }
    when.light_preset = preset;
    when.light_was_preset = light.was.map(str::to_string);
    Ok(when)
}
