//! LED presets, PC-wide as curve presets (DESIGN.md "The LED canvas", point 16).

use super::*;
use crate::config::{parse_led_preset, parse_profile, write_led_preset, write_profile};
use crate::led::{Color, LedState};
use crate::preset_store::{PresetError, Store, delete, detach, link, save_as, update, uses};

const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";

fn device() -> DeviceId {
    DeviceId(THROTTLE.parse().unwrap())
}

/// Button 1: the gear (toggle, both lists, its own). Button 2: one red LED. Button 3: the device's group g1 blue,
/// with its own condition. Button 4: linked to the preset "Gear".
fn profile_text(extra: &str) -> String {
    let t = |led: &str| format!("{{ device = \"{THROTTLE}\", led = \"{led}\" }}");
    format!(
        r#"format = 1
[profile]
name = "Presets"
{extra}

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 1 }}
[[stack.action]]
leds = [
  {{ targets = [{gear}], color = "red", blink = "fast" }},
  {{ wait_ms = 4000 }},
  {{ targets = [{gear}], color = "green" }},
]
leds_off = [{{ targets = [{gear}], color = "off" }}]
toggle = true

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 2 }}
[[stack.action]]
to = {{ device = "{THROTTLE}", led = "onboard:5", color = "red" }}

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 3 }}
[[stack.action]]
to = {{ device = "{THROTTLE}", group = "g1", color = "blue" }}
when = [{{ device = "00000000-0000-0000-0000-000000000001", button = 9 }}]

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 4 }}
[[stack.action]]
led_preset = "Gear"
"#,
        gear = t("onboard:7"),
    )
}

fn profile() -> Profile {
    parse_profile(&profile_text("")).unwrap()
}

fn kind(p: &Profile, s: usize) -> &ActionKind {
    &p.stacks[s].actions[0].kind
}

fn links(p: &Profile, s: usize) -> (Option<&str>, Option<&str>) {
    match kind(p, s) {
        ActionKind::Led {
            preset, was_preset, ..
        } => (
            preset.as_ref().map(|l| l.name.as_str()),
            was_preset.as_deref(),
        ),
        _ => panic!("not an LED action"),
    }
}

fn lists(p: &Profile, s: usize) -> (&[LedLine], &[LedLine], bool) {
    match kind(p, s) {
        ActionKind::Led {
            lines, off, setup, ..
        } => (lines, off, setup.toggle),
        _ => panic!("not an LED action"),
    }
}

/// A preset made from button 1 (the gear), and the PC's presets holding it.
fn gear() -> (Profile, LedPreset, Presets) {
    let mut p = profile();
    let gear = save_as(
        &mut p,
        0,
        0,
        crate::preset_store::new_id(),
        "Gear",
        &Store::<LedPreset>::default(),
    )
    .unwrap();
    let presets = leds(vec![gear.clone()], Vec::new());
    (p, gear, presets)
}

/// Whatever reads a linked action trusts its copy: written and read back, mounted again, every
/// linked action holds exactly its preset's lists and toggle.
fn copies_equal_their_presets(p: &Profile, presets: &Presets) {
    let mut back = parse_profile(&write_profile(p)).unwrap();
    assert!(mount(&mut back, presets).is_empty());
    assert_eq!(back, *p, "{}", write_profile(p));
    for action in back.stacks.iter().flat_map(|s| &s.actions) {
        if let ActionKind::Led {
            setup,
            lines,
            off,
            preset: Some(link),
            ..
        } = &action.kind
        {
            let preset = presets
                .leds
                .find(link)
                .expect("linked to a preset that's there");
            assert_eq!(
                (lines, off, setup.toggle),
                (&preset.lines, &preset.off, preset.toggle)
            );
        }
    }
}

#[test]
fn a_preset_file_reads_and_writes_back() {
    let (_, gear, _) = gear();
    assert!(gear.toggle, "the toggle tick is the preset's");
    let text = write_led_preset(&gear);
    assert!(text.contains("[led_preset]"), "{text}");
    assert_eq!(parse_led_preset(&text).unwrap(), gear, "{text}");
    let once = LedPreset {
        toggle: false,
        on_press: true,
        ..gear.clone()
    };
    let text = write_led_preset(&once);
    assert!(text.contains("on_press = true"), "{text}");
    assert_eq!(parse_led_preset(&text).unwrap(), once, "{text}");
    let text = write_led_preset(&gear);
    for (from, to, says) in [
        ("name = \"Gear\"", "name = \" \"", "needs a name"),
        ("color = \"green\"", "sequence = \"Up\"", "no `sequence`"),
    ] {
        let err = parse_led_preset(&text.replacen(from, to, 1))
            .unwrap_err()
            .to_string();
        assert!(err.contains(says), "{says}: {err}");
    }
}

#[test]
fn a_linked_button_gets_its_preset_at_load_and_one_missing_stays_dark() {
    let (_, _, presets) = gear();
    let mut p = profile();
    assert_eq!(lists(&p, 3).0.len(), 0, "nothing before it's mounted");
    assert!(mount(&mut p, &presets).is_empty());
    assert_eq!(lists(&p, 3), lists(&p, 0), "the gear's lists and toggle");
    assert_eq!(links(&p, 3), (Some("Gear"), None));
    let mut lone = profile();
    assert_eq!(
        mount(&mut lone, &Presets::default()),
        ["stack 4, action 1: no LED preset \"Gear\" in the presets folder"]
    );
    assert!(lists(&lone, 3).0.is_empty(), "its LEDs stay dark");
    let written = write_profile(&p);
    assert!(
        written.contains(&format!(
            "led_preset = {{ id = \"{}\", name = \"Gear\" }}",
            presets.leds.iter().next().unwrap().id
        )),
        "the ID now, the name beside it: {written}"
    );
    copies_equal_their_presets(&p, &presets);
}

#[test]
fn save_as_preset_then_load_it_on_another_button() {
    let (mut p, gear, presets) = gear();
    assert_eq!(links(&p, 0), (Some("Gear"), None), "saved: linked");
    link(&mut p, 1, 0, &gear);
    assert_eq!(lists(&p, 1), lists(&p, 0), "the same lists, the toggle too");
    let used = uses([&p], &presets.leds);
    assert_eq!(
        used[&gear.id],
        [(0, 0, 0), (0, 1, 0), (0, 3, 0)],
        "used by 3 buttons"
    );
    assert_eq!(
        save_as(
            &mut p,
            1,
            0,
            crate::preset_store::new_id(),
            "GEAR",
            &presets.leds
        ),
        Err(PresetError::NameTaken),
        "case aside"
    );
    assert_eq!(
        save_as(
            &mut p,
            1,
            0,
            crate::preset_store::new_id(),
            "  ",
            &presets.leds
        ),
        Err(PresetError::NoName)
    );
    mount(&mut p, &presets);
    copies_equal_their_presets(&p, &presets);
}

#[test]
fn editing_a_preset_changes_every_button_using_it() {
    let (mut p, mut gear, _) = gear();
    mount(&mut p, &leds(vec![gear.clone()], Vec::new()));
    gear.lines = vec![LedLine::Show {
        targets: vec![LedTarget::Group {
            device: device(),
            id: ItemId(1),
        }],
        show: LedState::Solid(Color::rgb(0, 255, 0)),
    }];
    gear.off.clear();
    gear.toggle = false;
    assert_eq!(update(&mut p, &gear), 2, "button 1 and button 4");
    for s in [0, 3] {
        assert_eq!(lists(&p, s), (gear.lines.as_slice(), &[][..], false));
    }
    let presets = leds(vec![gear], Vec::new());
    copies_equal_their_presets(&p, &presets);
}

#[test]
fn detach_keeps_the_steps_as_the_buttons_own() {
    let (mut p, mut gear, _) = gear();
    detach::<LedPreset>(&mut p, 0, 0);
    let before = kind(&p, 0).clone();
    gear.toggle = false;
    assert_eq!(update(&mut p, &gear), 1, "button 4 only");
    assert_eq!(*kind(&p, 0), before, "detached: it doesn't follow");
    assert_eq!(links(&p, 0), (None, None));
}

#[test]
fn deleting_a_preset_leaves_each_button_its_steps_marked() {
    let (mut p, gear, presets) = gear();
    mount(&mut p, &presets);
    let before = lists(&p, 3).0.to_vec();
    assert_eq!(delete(&mut p, &gear), 2, "the question: used by 2 buttons");
    for s in [0, 3] {
        assert_eq!(links(&p, s), (None, Some("Gear")));
    }
    assert_eq!(
        lists(&p, 3).0,
        before.as_slice(),
        "nothing changes on the device"
    );
    let text = write_profile(&p);
    assert!(text.contains("was_preset = \"Gear\""), "{text}");
    assert_eq!(parse_profile(&text).unwrap(), p, "{text}");
    // A link to it brought back (an undo, another profile) still loads, from `deleted\`, as a marked copy.
    let archived = leds(Vec::new(), vec![("gear".into(), gear)]);
    let mut back = profile();
    assert!(
        mount(&mut back, &archived).is_empty(),
        "it loads: not missing"
    );
    assert_eq!(links(&back, 3), (None, Some("Gear")));
    assert_eq!(lists(&back, 3).0, before.as_slice());
}

#[test]
fn renaming_touches_no_profile_and_keeps_every_link() {
    let (mut p, gear, presets) = gear();
    mount(&mut p, &presets);
    let before = write_profile(&p);
    let renamed = presets.leds.rename(gear.id, "Landing gear").unwrap();
    let presets = leds(vec![renamed], Vec::new());
    // The profile as it was saved (its links still say "Gear"): every link finds the preset by its ID.
    let mut p = parse_profile(&before).unwrap();
    assert!(mount(&mut p, &presets).is_empty());
    assert_eq!(
        links(&p, 3),
        (Some("Landing gear"), None),
        "the name refreshed"
    );
    copies_equal_their_presets(&p, &presets);
    // Two of the same name (a copy from another PC): both load, the second renamed.
    let other = LedPreset {
        id: crate::preset_store::new_id(),
        name: "landing GEAR".into(),
        ..gear
    };
    let both = Store::new(vec![presets.leds.iter().next().unwrap().clone(), other]);
    let names: Vec<_> = both.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Landing gear", "landing GEAR 2"]);
}

#[test]
fn a_preset_keeps_the_conditions_out() {
    // Button 3's action has its own condition: saved as a preset, the condition stays the button's.
    let mut p = profile();
    let blue = save_as(
        &mut p,
        2,
        0,
        crate::preset_store::new_id(),
        "Weapons blue",
        &Store::<LedPreset>::default(),
    )
    .unwrap();
    link(&mut p, 1, 0, &blue);
    assert!(!p.stacks[2].actions[0].when.is_empty());
    assert!(
        p.stacks[1].actions[0].when.is_empty(),
        "not carried by the preset"
    );
    assert_eq!(
        save_as(
            &mut p,
            9,
            0,
            crate::preset_store::new_id(),
            "X",
            &Store::<LedPreset>::default()
        ),
        Err(PresetError::WrongAction)
    );
}

#[test]
fn a_profile_with_its_own_copy_of_the_groups_reads_a_preset_through_its_copies() {
    // The device's group g1 (Weapons), copied in this profile as g7: the preset names g1, the profile reads g7.
    let own = format!(
        "own_led_groups = [\"{THROTTLE}\"]\nnext_id = 8\n\n[[led_group]]\nid = \"g7\"\nname = \"Weapons\"\ndevice = \"{THROTTLE}\"\nleds = [\"onboard:1\"]\ncopied_from = \"g1\"\n\n[[led_group]]\nid = \"g6\"\nname = \"Lights\"\ndevice = \"{THROTTLE}\"\nleds = [\"onboard:9\"]"
    );
    let text = profile_text(&own).replace("group = \"g1\"", "group = \"g7\"");
    let mut p = parse_profile(&text).unwrap();
    let blue = save_as(
        &mut p,
        2,
        0,
        crate::preset_store::new_id(),
        "Weapons blue",
        &Store::<LedPreset>::default(),
    )
    .unwrap();
    assert_eq!(
        blue.lines[0].targets(),
        [LedTarget::Group {
            device: device(),
            id: ItemId(1)
        }],
        "the preset holds the device's group"
    );
    assert_eq!(
        lists(&p, 2).0[0].targets(),
        [LedTarget::Group {
            device: device(),
            id: ItemId(7)
        }],
        "the button reads the profile's copy"
    );
    // A group of the copy alone can't go in a preset (it's the PC's).
    let mut q = parse_profile(&text.replace("group = \"g7\"", "group = \"g6\"")).unwrap();
    assert_eq!(
        save_as(
            &mut q,
            2,
            0,
            crate::preset_store::new_id(),
            "Lights",
            &Store::<LedPreset>::default()
        ),
        Err(PresetError::ProfileGroup)
    );
}

#[test]
fn a_group_deleted_leaves_a_preset() {
    // G14: a preset on the device's group g1 alone names nothing once it's gone (its file goes).
    let mut p = profile();
    let mut blue = save_as(
        &mut p,
        2,
        0,
        crate::preset_store::new_id(),
        "Weapons blue",
        &Store::<LedPreset>::default(),
    )
    .unwrap();
    let mut gear = gear().1;
    assert!(
        blue.forget_group(device(), ItemId(1)),
        "nothing left: its file goes"
    );
    assert!(
        !gear.forget_group(device(), ItemId(1)),
        "the gear doesn't name it"
    );
}

#[test]
fn a_linked_action_in_a_profile_says_what_is_wrong() {
    let base = profile_text("");
    for (to, says) in [
        (
            "led_preset = \"Gear\"\ntoggle = true",
            "no `leds`, `leds_off`, `toggle` or `was_preset`",
        ),
        (
            "led_preset = \"Gear\"\nwas_preset = \"Old\"",
            "no `leds`, `leds_off`, `toggle` or `was_preset`",
        ),
        ("led_preset = \" \"", "names an LED preset"),
    ] {
        let text = base.replacen("led_preset = \"Gear\"", to, 1);
        let err = parse_profile(&text).unwrap_err().to_string();
        assert!(err.contains(says), "{says}: {err}");
    }
}

#[test]
fn a_missing_preset_is_an_orange_finding_with_its_place() {
    let (_, _, presets) = gear();
    let p = profile();
    assert!(crate::go::missing_led_presets(&p, &presets).is_empty());
    let missing = crate::go::missing_led_presets(&p, &Presets::default());
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].name, "Gear");
    assert_eq!(missing[0].places, [(p.stacks[3].mode, p.stacks[3].input)]);
    let v = crate::go::Verdict::Go.with_missing_led_presets(&missing);
    assert!(v.allows(false), "never a block");
    assert_eq!(v.level(), crate::level::Level::Orange);
}

fn leds(list: Vec<LedPreset>, archived: Vec<(String, LedPreset)>) -> Presets {
    Presets {
        leds: Store::with_deleted(list, archived),
        ..Presets::default()
    }
}

// A condition's light linked to an LED preset (DESIGN.md "A condition's light": presets linked as a button's).

use crate::preset_store::{
    LightAt, conditions, detach_light, is_used, light_uses, link_light, linked_lights,
};
use crate::profile::ItemId;

/// Stack 1 (button 5): its own condition, its light linked to "Gear". Stack 2 (an axis): an action's own condition
/// lit by "Gear", and two axis actions linked to the shared condition c5, whose light is "Gear" too.
fn lights_text() -> String {
    let dev = "00000000-0000-0000-0000-000000000001";
    format!(
        r#"format = 1
[profile]
name = "Lights"

[[shared_condition]]
id = "c5"
when = [{{ device = "{dev}", button = 7 }}]
light_preset = "Gear"

[[stack]]
from = {{ device = "{dev}", button = 5 }}
when = [{{ device = "{dev}", button = 6 }}]
light_preset = "Gear"
[[stack.action]]
to = {{ vjoy = 1, button = 1 }}

[[stack]]
from = {{ device = "{dev}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
when = [{{ device = "{dev}", button = 8 }}]
light_preset = "Gear"
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
shared_condition = "c5"
[[stack.action]]
to = {{ vjoy = 1, axis = "y" }}
shared_condition = "c5"
"#
    )
}

fn lights_profile(presets: &Presets) -> Profile {
    let mut p = parse_profile(&lights_text()).unwrap();
    assert_eq!(mount(&mut p, presets), Vec::<String>::new());
    p
}

fn light_of(p: &Profile, at: LightAt) -> &crate::condition::Conditions {
    conditions(p, at).unwrap()
}

const ALL: [LightAt; 3] = [
    LightAt::Stack(0),
    LightAt::Action(1, 0),
    LightAt::Shared(ItemId(5)),
];

#[test]
fn a_light_takes_its_presets_press_list_only_at_mount() {
    let (_, gear, presets) = gear();
    assert!(
        gear.toggle && !gear.off.is_empty(),
        "the gear has more than a light uses"
    );
    assert!(more_than_a_light(&gear));
    let p = lights_profile(&presets);
    for at in ALL {
        let when = light_of(&p, at);
        assert_eq!(when.light, gear.lines, "{at:?}: the Press list");
        let id = when.light_preset.as_ref().and_then(|l| l.id);
        assert_eq!(id, Some(gear.id), "{at:?}: by its ID now");
    }
    // The linked actions' copies follow their shared condition.
    for a in [1, 2] {
        assert_eq!(p.stacks[1].actions[a].when.light, gear.lines);
        assert!(p.stacks[1].actions[a].when.light_preset.is_some());
    }
    // A shared light counts once; the copies are not holders.
    assert_eq!(linked_lights(&p, &gear), ALL);
    let used = light_uses([&p], &presets.leds);
    assert_eq!(used[&gear.id].len(), 3);
    assert!(is_used(&p, &gear));
    // The file holds only the link, never the lines.
    let text = write_profile(&p);
    assert_eq!(text.matches("light_preset = {").count(), 3, "{text}");
    assert!(!text.contains("light = ["), "{text}");
    let mut back = parse_profile(&text).unwrap();
    assert!(mount(&mut back, &presets).is_empty());
    assert_eq!(back, p);
}

#[test]
fn a_light_with_its_preset_missing_stays_dark_and_says_where() {
    let mut p = parse_profile(&lights_text()).unwrap();
    let problems = mount(&mut p, &Presets::default());
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(
        problems[0].starts_with("stack 1, its light: no LED preset \"Gear\""),
        "{problems:?}"
    );
    assert!(light_of(&p, LightAt::Stack(0)).light.is_empty());
    assert!(
        light_of(&p, LightAt::Stack(0)).has_light(),
        "the link kept for when the preset comes back"
    );
    // Written back as it was: the link by name.
    let text = write_profile(&p);
    assert_eq!(text.matches("light_preset = \"Gear\"").count(), 3, "{text}");
}

#[test]
fn edit_for_all_changes_every_light_and_never_takes_the_toggle() {
    let (_, mut gear, presets) = gear();
    let mut p = lights_profile(&presets);
    gear.lines.truncate(1);
    assert_eq!(update(&mut p, &gear), 3);
    for at in ALL {
        assert_eq!(light_of(&p, at).light, gear.lines, "{at:?}");
    }
    let copy = &p.stacks[1].actions[2].when;
    assert_eq!(copy.light, gear.lines, "a linked action's copy follows");
}

#[test]
fn load_and_detach_on_a_light() {
    let (_, gear, presets) = gear();
    let mut p = lights_profile(&presets);
    let shared = LightAt::Shared(ItemId(5));
    detach_light::<LedPreset>(&mut p, shared);
    let when = light_of(&p, shared);
    assert!(when.light_preset.is_none(), "detached");
    assert_eq!(when.light, gear.lines, "its lines kept as its own");
    assert!(
        p.stacks[1].actions[1].when.light_preset.is_none(),
        "the copies follow"
    );
    link_light(&mut p, shared, &gear);
    assert!(p.stacks[1].actions[1].when.light_preset.is_some());
    // A light on no condition takes nothing (never there: the last condition takes it).
    let mut bare = profile();
    link_light(&mut bare, LightAt::Stack(1), &gear);
    assert!(!light_of(&bare, LightAt::Stack(1)).has_light());
}

#[test]
fn deleting_a_preset_leaves_each_light_its_lines_marked() {
    let (_, gear, presets) = gear();
    let mut p = lights_profile(&presets);
    assert_eq!(delete(&mut p, &gear), 3);
    for at in ALL {
        let when = light_of(&p, at);
        assert!(when.light_preset.is_none(), "{at:?}");
        assert_eq!(when.light_was_preset.as_deref(), Some("Gear"), "{at:?}");
        assert_eq!(
            when.light, gear.lines,
            "{at:?}: nothing changes on the device"
        );
    }
    let text = write_profile(&p);
    assert_eq!(
        text.matches("light_was_preset = \"Gear\"").count(),
        3,
        "{text}"
    );
    let mut back = parse_profile(&text).unwrap();
    assert!(mount(&mut back, &presets).is_empty());
    assert_eq!(back, p);
    // A link that comes back (an undo) mounts from the archive as a marked copy.
    let mut undone = parse_profile(&lights_text()).unwrap();
    let archived = leds(Vec::new(), vec![("gear".into(), gear.clone())]);
    assert!(mount(&mut undone, &archived).is_empty());
    let when = light_of(&undone, LightAt::Stack(0));
    assert_eq!(when.light_was_preset.as_deref(), Some("Gear"));
    assert_eq!(when.light, gear.lines);
}

#[test]
fn a_rename_follows_on_the_lights_in_memory() {
    let (_, gear, presets) = gear();
    let mut p = lights_profile(&presets);
    let mut renamed = gear.clone();
    renamed.name = "Wheels".into();
    crate::preset_store::refresh_names(&mut p, &leds(vec![renamed], Vec::new()).leds);
    let name = |w: &crate::condition::Conditions| w.light_preset.as_ref().unwrap().name.clone();
    assert_eq!(name(light_of(&p, LightAt::Stack(0))), "Wheels");
    assert_eq!(name(&p.stacks[1].actions[1].when), "Wheels", "a copy too");
}

#[test]
fn save_as_preset_from_a_light_keeps_only_a_press_list() {
    let (p, gear, presets) = gear();
    let lines = gear.lines.clone();
    let id = crate::preset_store::new_id();
    let new = from_light(&p, &lines, id, " Wheels ", &presets.leds).unwrap();
    assert_eq!(
        (new.id, new.name.as_str(), &new.lines),
        (id, "Wheels", &lines)
    );
    assert!(!more_than_a_light(&new));
    let taken = from_light(&p, &lines, id, "gear", &presets.leds);
    assert_eq!(taken, Err(PresetError::NameTaken));
    let empty = from_light(&p, &lines, id, " ", &presets.leds);
    assert_eq!(empty, Err(PresetError::NoName));
}

#[test]
fn a_light_preset_beside_lines_or_on_no_condition_is_refused() {
    let dev = "00000000-0000-0000-0000-000000000001";
    let head = format!(
        "format = 1\n[profile]\nname = \"x\"\n\n[[stack]]\nfrom = {{ device = \"{dev}\", button = 5 }}\n"
    );
    let when = format!("when = [{{ device = \"{dev}\", button = 6 }}]\n");
    let cases = [
        format!("{head}{when}light_preset = \"Gear\"\nlight = [{{ wait_ms = 100 }}]\n"),
        format!("{head}light_preset = \"Gear\"\n"),
        format!("{head}{when}light_was_preset = \"Gear\"\n"),
    ];
    for text in cases {
        assert!(parse_profile(&text).is_err(), "{text}");
    }
}

/// On a Screen (DESIGN.md "The Screen action", point 8): the preset's "Press" goes with the second text, its "Press again" with the first;
/// with one text, its "Press" only. A group deleted leaves its words. Saved from one, it comes back the same.
#[test]
fn a_screens_light_links_to_a_preset() {
    let screen = |again: &str| {
        format!(
            "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 12 }}\n[[stack.action]]\n\
             screen = {{ on = {{ device = \"{THROTTLE}\", button = 12 }}, text = \"Gear\"{again}, led_preset = \"Gear\" }}\n"
        )
    };
    let (_, gear, presets) = gear();
    let read = |again: &str| {
        let text = format!("format = 1\n[profile]\nname = \"S\"\n{}", screen(again));
        let mut p = parse_profile(&text).unwrap();
        assert!(mount(&mut p, &presets).is_empty());
        copies_equal_their_presets(&p, &presets);
        p
    };
    let light = |p: &Profile| {
        let (lines, off) = kind(p, 0).led_lists();
        (lines.to_vec(), off.to_vec())
    };
    let mut two = read(", again = { text = \"Down\" }");
    assert_eq!(light(&two), (gear.lines.clone(), gear.off.clone()));
    assert_eq!(light(&read("")), (Vec::new(), gear.lines.clone()));
    detach::<LedPreset>(&mut two, 0, 0);
    let saved = LedPreset::from_action(&two, 0, 0, gear.id, "Gear").unwrap();
    assert_eq!(saved, gear);
    // The group its light names, gone: the words stay.
    let group = ItemId(1);
    if let Some((lines, off)) = two.stacks[0].actions[0].kind.led_lists_mut() {
        *lines = vec![LedLine::Show {
            targets: vec![LedTarget::Group {
                device: device(),
                id: group,
            }],
            show: LedState::Solid(Color::rgb(255, 0, 0)),
        }];
        off.clear();
    }
    assert_eq!(two.forget_group(device(), group).actions, 1);
    assert_eq!(light(&two), (Vec::new(), Vec::new()));
    assert!(matches!(kind(&two, 0), ActionKind::Screen(_)));
}
