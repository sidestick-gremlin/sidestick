use super::*;

const A: &str = "0b1c2d3e-0000-4000-8000-000000000001";
const B: &str = "0b1c2d3e-0000-4000-8000-000000000002";
const CURVE: &str = "8a1d4e6f-2b3c-4d5e-8f90-a1b2c3d4e5f6";

/// A profile naming A (a stack, a mode painting A's group g1) and B (a light), linking the curve preset.
fn profile_text() -> String {
    format!(
        r##"format = 1

[profile]
name = "Star Citizen"
next_id = 3

[[device]]
id = "{A}"

[[mode]]
id = "m1"
name = "Combat"
leds = [{{ device = "{A}", group = "g1", color = "red" }}]

[[stack]]
from = {{ device = "{A}", axis = "x" }}

[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
preset = {{ id = "{CURVE}", name = "Precision" }}

[[stack]]
from = {{ device = "{A}", button = 1 }}

[[stack.action]]
to = {{ vjoy = 1, button = 1 }}
when = [{{ device = "{B}", button = 2 }}]
"##
    )
}

fn curve_text(expo: f64) -> String {
    format!(
        "format = 1\n\n[preset]\nid = \"{CURVE}\"\nname = \"Precision\"\ncurve = {{ expo = {expo} }}\n"
    )
}

/// The sender's PC: A (a LEFT stick, serial, path, a group g1) and B (a throttle).
fn sender() -> Bindings {
    config::parse_bindings(&format!(
        r#"format = 1

[[device]]
id = "{A}"
label = "LEFT stick"
vid = 0x3344
pid = 0x8384
name = "LEFT VPC Stick MT-50CM3"
serial = "012D3000"
path = 'C:\some\path'
axes = ["x", "y", "z"]
buttons = 32
hats = 0
next_group = 2
[[device.led_group]]
id = "g1"
name = "Grip"
leds = ["slave:1", "slave:2"]

[[device]]
id = "{B}"
label = "Throttle"
vid = 0x3344
pid = 0x0194
name = "VPC Throttle"
axes = ["x", "y"]
buttons = 64
hats = 1
"#
    ))
    .unwrap()
}

fn fingerprint(
    vid: u16,
    pid: u16,
    name: &str,
    axes: &[crate::input::Axis],
    buttons: u16,
    hats: u8,
) -> crate::bindings::Fingerprint {
    crate::bindings::Fingerprint {
        vid,
        pid,
        name: name.to_string(),
        serial: Some("S".to_string()),
        interface: None,
        path: None,
        axes: axes.to_vec(),
        buttons,
        hats,
    }
}

fn stick(pid: u16, name: &str) -> crate::bindings::Fingerprint {
    use crate::input::Axis::*;
    fingerprint(0x3344, pid, name, &[X, Y, Z], 32, 0)
}

fn exported() -> ExportFile {
    export(
        &profile_text(),
        None,
        vec![FilePreset {
            folder: Folder::Curves,
            text: curve_text(0.3),
        }],
        &sender(),
    )
    .unwrap()
}

fn no_presets() -> Presets {
    Presets::default()
}

#[test]
fn the_file_reads_back_as_written() {
    let file = exported();
    let again = read(&write(&file)).unwrap();
    assert_eq!(again, file);
}

#[test]
fn devices_travel_without_serial_path_or_the_unit() {
    let file = exported();
    assert_eq!(file.devices.len(), 2, "A by its stack, B by a condition");
    for d in &file.devices {
        assert_eq!(d.fingerprint.serial, None);
        assert_eq!(d.fingerprint.path, None);
        assert!(d.led_groups.is_empty() && d.calibration == Default::default());
    }
    let text = write(&file);
    assert!(
        !text.contains("012D3000") && !text.contains("some"),
        "{text}"
    );
}

#[test]
fn the_groups_it_uses_travel_as_its_own_copy() {
    let file = exported();
    let p = config::parse_profile(&file.profile).unwrap();
    assert!(p.owns_groups(DeviceId(A.parse().unwrap())));
    let copy: Vec<_> = p.led_groups.iter().filter(|g| !g.mounted).collect();
    assert_eq!(copy.len(), 1);
    assert_eq!(copy[0].name, "Grip");
    assert!(
        copy[0].origin.is_some(),
        "a linked LED preset finds it by its origin"
    );
    // The mode paints the copy, not the device's g1.
    assert!(!file.profile.contains("group = \"g1\""), "{}", file.profile);
}

#[test]
fn a_profile_using_no_group_goes_out_as_it_is() {
    let text = profile_text().replace(
        &format!("leds = [{{ device = \"{A}\", group = \"g1\", color = \"red\" }}]\n"),
        "",
    );
    let mut b = sender();
    b.devices[0].led_groups.clear();
    let file = export(&text, None, vec![], &b).unwrap();
    assert_eq!(file.profile, text);
}

#[test]
fn reading_refuses_what_isnt_ours() {
    assert!(matches!(read(&profile_text()), Err(ExportError::NotExport)));
    assert!(matches!(
        read("not toml at all ["),
        Err(ExportError::NotExport)
    ));
    let newer = write(&exported()).replace("format = 1\nkind", "format = 9\nkind");
    assert!(matches!(read(&newer), Err(ExportError::Newer(9))));
    let big = " ".repeat(MAX_BYTES + 1);
    assert!(matches!(read(&big), Err(ExportError::TooBig)));
    let broken = write(&exported()).replace("[profile]", "[profil]");
    assert!(matches!(
        read(&broken),
        Err(ExportError::Part("profile", _))
    ));
}

#[test]
fn your_own_export_comes_back_with_its_ids() {
    let file = exported();
    let plan = plan(&file, &sender(), &[]).unwrap();
    assert!(plan.devices.iter().all(|d| d.found == Found::Kept));
    let out = apply(&file, &plan, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert!(out.profile.contains(A) && out.profile.contains(B));
    assert!(out.missing.is_empty() && out.found.is_empty());
}

#[test]
fn a_renamed_stick_is_found_and_every_id_is_this_pcs() {
    let file = exported();
    let mut here = Bindings::default();
    let renamed = here.add("Their stick".into(), stick(0x0200, "My stick")); // other name and product ID
    let plan = plan(&file, &here, &[]).unwrap();
    let a = &plan
        .devices
        .iter()
        .find(|d| d.device.label == "LEFT stick")
        .unwrap();
    assert_eq!(a.found, Found::One(renamed));
    let b = &plan
        .devices
        .iter()
        .find(|d| d.device.label == "Throttle")
        .unwrap();
    assert_eq!(b.found, Found::Missing, "no throttle here");
    let out = apply(&file, &plan, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert!(!out.profile.contains(A), "no old ID left:\n{}", out.profile);
    assert!(out.profile.contains(&renamed.0.to_string()));
    assert!(out.profile.contains(B), "a missing device keeps its ID");
    assert_eq!(out.missing.len(), 1);
    assert_eq!(out.missing[0].id.0.to_string(), B);
    config::parse_profile(&out.profile).unwrap();
}

#[test]
fn a_tie_is_broken_by_the_name_then_the_product_id() {
    let file = exported();
    let mut here = Bindings::default();
    let _other = here.add("x".into(), stick(0x0300, "RIGHT"));
    let same_name = here.add("y".into(), stick(0x0301, "LEFT VPC Stick MT-50CM3"));
    let p = plan(&file, &here, &[]).unwrap();
    assert_eq!(p.devices[0].found, Found::One(same_name));

    let mut here = Bindings::default();
    let _other = here.add("x".into(), stick(0x0300, "RIGHT"));
    let same_pid = here.add("y".into(), stick(0x8384, "LEFT"));
    let p = plan(&file, &here, &[]).unwrap();
    assert_eq!(p.devices[0].found, Found::One(same_pid));
}

#[test]
fn a_tie_left_is_asked_and_an_answer_can_take_a_device_once() {
    // Two sticks of the profile, two of this PC, all the same layout and none named alike: two ties.
    let mut sender = sender();
    let mut left2 = sender.devices[0].clone();
    left2.id = DeviceId(Uuid::new_v4());
    left2.label = "RIGHT stick".into();
    left2.fingerprint.name = "RIGHT VPC".into();
    left2.fingerprint.pid = 0x8385;
    left2.led_groups.clear();
    sender.devices.push(left2.clone());
    let text = profile_text().replace(
        &format!("when = [{{ device = \"{B}\", button = 2 }}]"),
        &format!("when = [{{ device = \"{}\", button = 2 }}]", left2.id.0),
    );
    let file = export(
        &text,
        None,
        vec![FilePreset {
            folder: Folder::Curves,
            text: curve_text(0.3),
        }],
        &sender,
    )
    .unwrap();
    let mut here = Bindings::default();
    let one = here.add("1".into(), stick(0x0001, "Theirs 1"));
    let two = here.add("2".into(), stick(0x0002, "Theirs 2"));
    let p = plan(&file, &here, &[]).unwrap();
    assert_eq!(p.ties().count(), 2);
    let a = DeviceId(A.parse().unwrap());
    // Both answered with the same device: the second can't take it.
    let picks = BTreeMap::from([(a, Some(one)), (left2.id, Some(one))]);
    let out = apply(&file, &p, &picks, &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(out.found, vec![("LEFT stick".to_string(), one)]);
    assert_eq!(out.missing.len(), 1);
    // Answered right: both found.
    let picks = BTreeMap::from([(a, Some(two)), (left2.id, Some(one))]);
    let out = apply(&file, &p, &picks, &no_presets(), Uuid::new_v4).unwrap();
    assert!(out.missing.is_empty());
    assert!(out.profile.contains(&two.0.to_string()) && out.profile.contains(&one.0.to_string()));
    // Not answered ("Not this one"): missing, never a guess.
    let out = apply(&file, &p, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(out.missing.len(), 2);
}

#[test]
fn two_of_the_profiles_devices_fitting_one_here_are_asked() {
    // The other way round is a tie too: the profile's LEFT and "Other" both fit the one stick here, so both are asked,
    // never the first in the file.
    let mut sender = sender();
    let mut a2 = sender.devices[0].clone();
    a2.id = DeviceId(Uuid::new_v4());
    a2.fingerprint.name = "Other".into();
    a2.led_groups.clear();
    sender.devices.push(a2.clone());
    let text = format!(
        "{}\n[[stack]]\nfrom = {{ device = \"{}\", axis = \"y\" }}\n\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"y\" }}\n",
        profile_text(),
        a2.id.0
    );
    let file = export(&text, None, vec![], &sender).unwrap();
    let mut here = Bindings::default();
    let only = here.add("x".into(), stick(0x0001, "LEFT VPC Stick MT-50CM3"));
    let p = plan(&file, &here, &[]).unwrap();
    let found: Vec<_> = p.devices.iter().map(|d| d.found.clone()).collect();
    assert_eq!(
        found
            .iter()
            .filter(|f| **f == Found::Tie(vec![only]))
            .count(),
        2,
        "{found:?}"
    );
    assert!(!found.contains(&Found::One(only)), "{found:?}");
    // Answered: the one picked gets it, the other is missing.
    let picks = BTreeMap::from([(a2.id, Some(only))]);
    let out = apply(&file, &p, &picks, &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(out.found, vec![(a2.label.clone(), only)]);
}

#[test]
fn a_name_taken_gets_a_number() {
    let file = exported();
    let p = plan(
        &file,
        &sender(),
        &["star citizen".into(), "Star Citizen (2)".into()],
    )
    .unwrap();
    assert_eq!(p.name, "Star Citizen (3)");
    let out = apply(&file, &p, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(
        config::parse_profile(&out.profile).unwrap().name,
        "Star Citizen (3)"
    );
}

fn presets_with(expo: f64, name: &str) -> Presets {
    let mut p = config::parse_preset(&curve_text(expo)).unwrap();
    p.name = name.into();
    Presets {
        curves: Store::new(vec![p]),
        ..Default::default()
    }
}

#[test]
fn the_same_preset_is_reused_another_kept_beside_ours() {
    let file = exported();
    let p = plan(&file, &sender(), &[]).unwrap();
    // The same: reused, nothing written.
    let out = apply(
        &file,
        &p,
        &BTreeMap::new(),
        &presets_with(0.3, "Precision"),
        Uuid::new_v4,
    )
    .unwrap();
    assert_eq!((out.reused, out.presets.len()), (1, 0));
    assert!(out.profile.contains(CURVE));
    // The same ID, other content: kept beside ours, a new ID and name; the profile links the new one.
    let new = Uuid::new_v4();
    let out = apply(
        &file,
        &p,
        &BTreeMap::new(),
        &presets_with(0.9, "Precision"),
        || new,
    )
    .unwrap();
    assert_eq!(
        out.renamed,
        vec![("Precision".to_string(), "Precision (2)".to_string())]
    );
    let written = config::parse_preset(&out.presets[0].text).unwrap();
    assert_eq!((written.id, written.name.as_str()), (new, "Precision (2)"));
    assert!(!out.profile.contains(CURVE) && out.profile.contains(&new.to_string()));
    // New here: written as it is.
    let out = apply(&file, &p, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(out.presets, file.presets);
}

#[test]
fn a_new_preset_whose_name_is_taken_gets_a_number() {
    let file = exported();
    let p = plan(&file, &sender(), &[]).unwrap();
    let mut ours = config::parse_preset(&curve_text(0.5)).unwrap();
    ours.id = Uuid::new_v4();
    let presets = Presets {
        curves: Store::new(vec![ours]),
        ..Default::default()
    };
    let out = apply(&file, &p, &BTreeMap::new(), &presets, Uuid::new_v4).unwrap();
    let written = config::parse_preset(&out.presets[0].text).unwrap();
    assert_eq!(written.name, "Precision (2)");
    assert_eq!(written.id.to_string(), CURVE, "its ID is free: kept");
}

#[test]
fn imported_twice_the_second_is_name_2_and_reuses_every_preset() {
    // The first import on another PC: its presets written, its missing devices bound.
    let file = exported();
    let mut here = Bindings::default();
    let p1 = plan(&file, &here, &[]).unwrap();
    let first = apply(&file, &p1, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    here.devices.extend(first.missing.clone());
    let curves: Vec<_> = (first.presets.iter())
        .map(|p| config::parse_preset(&p.text).unwrap())
        .collect();
    let presets = Presets {
        curves: Store::new(curves),
        ..Default::default()
    };
    let p2 = plan(&file, &here, std::slice::from_ref(&first.name)).unwrap();
    assert_eq!(p2.name, "Star Citizen (2)");
    assert!(
        p2.devices.iter().all(|d| d.found == Found::Kept),
        "the missing ones bound the first time"
    );
    let second = apply(&file, &p2, &BTreeMap::new(), &presets, Uuid::new_v4).unwrap();
    assert_eq!((second.reused, second.presets.len()), (1, 0));
    assert!(second.renamed.is_empty() && second.missing.is_empty());
}

#[test]
fn the_parked_stacks_travel_and_follow_the_devices() {
    let parked = format!(
        "format = 1\n\n[[parked]]\ndevice = \"{B}\"\ndate = \"2026-12-03\"\n\n[[parked.stack]]\nfrom = {{ device = \"{B}\", button = 3 }}\n\n[[parked.stack.action]]\nto = {{ vjoy = 1, button = 3 }}\n"
    );
    if crate::park::parse_archive(&parked).is_err() {
        // The archive's own layout changed: this test only needs one that reads.
        panic!(
            "fix the parked sample: {:?}",
            crate::park::parse_archive(&parked).err()
        );
    }
    let file = export(&profile_text(), Some(&parked), vec![], &sender()).unwrap();
    let file = read(&write(&file)).unwrap();
    let mut here = Bindings::default();
    let throttle = here.add("t".into(), {
        use crate::input::Axis::*;
        fingerprint(0x3344, 0x0999, "Their throttle", &[X, Y], 64, 1)
    });
    let p = plan(&file, &here, &[]).unwrap();
    let out = apply(&file, &p, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    let parked = out.parked.unwrap();
    assert!(!parked.contains(B) && parked.contains(&throttle.0.to_string()));
}

#[test]
fn remap_is_one_pass() {
    let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let ids = BTreeMap::from([(a, b), (b, c)]);
    let text = format!("{a} {b} {}", a.to_string().to_uppercase());
    assert_eq!(remap(&text, &ids), format!("{b} {c} {b}"));
    assert_eq!(remap("été", &ids), "été");
}

#[test]
fn a_text_with_triple_quotes_still_reads_back() {
    let mut file = exported();
    file.profile = file.profile.replace("Star Citizen", "Star ''' Citizen");
    assert_eq!(read(&write(&file)).unwrap(), file);
}

#[test]
fn the_example_profile_comes_back_the_same_through_an_import() {
    // apply() writes the profile through the app's own writer: nothing may be lost on the way.
    let text = include_str!("../../../../docs/examples/profile.toml");
    let once = config::write_profile(&config::parse_profile(text).unwrap());
    let file = export(text, None, vec![], &Bindings::default()).unwrap();
    let p = plan(&file, &Bindings::default(), &[]).unwrap();
    let out = apply(&file, &p, &BTreeMap::new(), &no_presets(), Uuid::new_v4).unwrap();
    assert_eq!(out.profile, once);
}

#[test]
fn a_preset_listed_twice_goes_once() {
    let twice = vec![
        FilePreset {
            folder: Folder::Curves,
            text: curve_text(0.3),
        },
        FilePreset {
            folder: Folder::Curves,
            text: curve_text(0.9),
        },
    ];
    let file = export(&profile_text(), None, twice, &sender()).unwrap();
    assert_eq!(
        file.presets,
        vec![FilePreset {
            folder: Folder::Curves,
            text: curve_text(0.3)
        }]
    );
}

#[test]
fn a_game_linked_here_already_stays_with_its_profile() {
    let text = profile_text().replace(
        "next_id = 3\n",
        "next_id = 3\nexecutables = [\"**/SC.exe\", \"**/Other.exe\"]\n",
    );
    let (out, dropped) = drop_taken_links(&text, &["**/sc.EXE".to_string()]).unwrap();
    assert_eq!(dropped, vec!["**/SC.exe".to_string()]);
    assert_eq!(
        config::parse_profile(&out).unwrap().executables,
        vec!["**/Other.exe".to_string()]
    );
    let (same, none) = drop_taken_links(&text, &[]).unwrap();
    assert!(none.is_empty() && same == text);
}

#[test]
fn a_hand_edited_file_brings_no_serial_here() {
    let text = write(&exported()).replace(
        "vid = 0x3344\npid = 0x8384",
        "vid = 0x3344\npid = 0x8384\nserial = \"SECRET\"",
    );
    assert!(text.contains("SECRET"));
    let file = read(&text).unwrap();
    assert!(file.devices.iter().all(|d| d.fingerprint.serial.is_none()));
}

#[test]
fn a_device_with_others_left_still_gets_one_after_the_exact_name() {
    // The profile's LEFT has its exact name here, "Other" fits both sticks: LEFT gets its own, "Other" the one left
    // (the other way round is asked only when both have that one candidate alone).
    let mut sender = sender();
    let mut a2 = sender.devices[0].clone();
    a2.id = DeviceId(Uuid::new_v4());
    a2.fingerprint.name = "Other".into();
    a2.led_groups.clear();
    sender.devices.push(a2.clone());
    let text = format!(
        "{}\n[[stack]]\nfrom = {{ device = \"{}\", axis = \"y\" }}\n\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"y\" }}\n",
        profile_text(),
        a2.id.0
    );
    let file = export(&text, None, vec![], &sender).unwrap();
    let mut here = Bindings::default();
    let exact = here.add("x".into(), stick(0x0001, "LEFT VPC Stick MT-50CM3"));
    let theirs = here.add("y".into(), stick(0x0002, "Theirs 2"));
    let p = plan(&file, &here, &[]).unwrap();
    let found = |id: DeviceId| {
        p.devices
            .iter()
            .find(|d| d.device.id == id)
            .unwrap()
            .found
            .clone()
    };
    assert_eq!(found(DeviceId(A.parse().unwrap())), Found::One(exact));
    assert_eq!(found(a2.id), Found::One(theirs));
}
