//! Axis setups, presets and curves.

use super::*;

#[test]
fn axis_extras_read_and_write_back() {
    let text = header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n\
         deadzone = { center = [-0.02, 0.08], high_end = 0.1 }\n\
         curve = { low = { expo = 0.5 }, high = \"linear\" }\n\
         limit = { low = 0.6, high = 0.9 }\nsmoothing = true\nsmoothing_ms = 20\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\ndeadzone = { center = 0.05 }\nlimit = 0.8\n",
    );
    let p = parse_profile(&text).unwrap();
    let ActionKind::Axis { setup, .. } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(setup.deadzone.center_band(), (-0.02, 0.08));
    assert_eq!(setup.curve, Curve::Linear);
    assert_eq!(setup.curve_low, Some(Curve::Expo(0.5)));
    assert_eq!((setup.limit.low(), setup.limit.high()), (0.6, 0.9));
    assert_eq!(setup.smoothing, Smoothing::Own(Duration::from_millis(20)));
    let written = write_profile(&p);
    assert!(
        written.contains("deadzone = { center = 0.05 }"),
        "{written}"
    );
    assert!(written.contains("limit = 0.8\n"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn preset_files_read_and_write_back() {
    let text = "format = 2\n\n[preset]\nname = \"Soft pitch\"\ndeadzone = { center = 0.04 }\n\
                curve = { expo = 0.5 }\nsmoothing = true\n";
    let preset = parse_preset(text).unwrap();
    assert_eq!(preset.name, "Soft pitch");
    assert_eq!(preset.setup.curve, Curve::Expo(0.5));
    assert_eq!(preset.setup.smoothing, Smoothing::Default);
    assert_eq!(write_preset(&preset), text);
    // A preset is an axis setup and nothing else.
    assert!(
        parse_preset("format = 2\n[preset]\nname = \"x\"\nto = { vjoy = 1, axis = \"x\" }\n")
            .is_err()
    );
    assert!(parse_preset("format = 2\n[preset]\nname = \" \"\n").is_err());
    assert!(parse_preset("format = 2\n[preset]\nname = \"x\"\nlimit = 2.0\n").is_err());
}

#[test]
fn the_example_preset_parses() {
    let preset = parse_preset(include_str!("../../../../../../docs/examples/preset.toml")).unwrap();
    assert_eq!(preset.name, "Soft pitch");
    assert_eq!(
        preset.setup.smoothing,
        Smoothing::Own(Duration::from_millis(40))
    );
}

#[test]
fn a_profile_links_a_preset_by_name_and_keeps_the_link_when_written() {
    let text = header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"y\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\npreset = \"Soft pitch\"\n",
    );
    let mut p = parse_profile(&text).unwrap();
    assert_eq!(
        p.stacks[0].actions[0].preset,
        Some(crate::preset_store::PresetLink::by_name("Soft pitch"))
    );
    let presets = crate::preset::Presets {
        curves: crate::preset_store::Store::new(vec![
            parse_preset("format = 1\n[preset]\nname = \"Soft pitch\"\ncurve = { expo = 0.5 }\n")
                .unwrap(),
        ]),
        ..Default::default()
    };
    assert!(crate::preset::mount(&mut p, &presets).is_empty());
    // Today's link by name, found by name once: written with the ID from now on, the name beside it.
    let written = write_profile(&p);
    let id = presets.curves.iter().next().unwrap().id;
    assert!(
        written.contains(&format!(
            "preset = {{ id = \"{id}\", name = \"Soft pitch\" }}\n"
        )),
        "{written}"
    );
    let mut back = parse_profile(&written).unwrap();
    assert_eq!(
        back.stacks[0].actions[0].preset.as_ref().unwrap().id,
        Some(id)
    );
    assert!(crate::preset::mount(&mut back, &presets).is_empty());
    assert_eq!(back, p, "read back: the same");
    assert!(
        !written.contains("expo"),
        "the preset's setup stays in the preset: {written}"
    );

    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"y\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\npreset = \"Soft pitch\"\ninvert = true\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\npreset = \"Soft pitch\"\n",
    ));
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found[0].contains("a preset is used as a whole"),
        "{}",
        found[0]
    );
    assert!(
        found[1].contains("`preset` only applies to axis actions"),
        "{}",
        found[1]
    );
}

#[test]
fn axis_extras_are_checked() {
    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\nrange = \"one-sided\"\ncurve = { high = { expo = 0.2 } }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\ncurve = { low = { points = [[-1, -1], [0, 0]] } }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\nrange = \"one-sided\"\nlimit = { high = 0.8 }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\nlimit = 1.5\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\nsmoothing = true\nsmoothing_ms = 5000\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\nsmoothing_ms = 50\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\ndeadzone = { center = [0.3, 0.1] }\n",
    ));
    let expected = [
        "a one-sided axis has one side: a single curve",
        "a curve through points already covers both sides",
        "a one-sided axis has one side: `limit = 0.8`",
        "output limit 1.5",
        "`smoothing_ms` goes from 1 to 1000",
        "`smoothing_ms` needs `smoothing = true`",
        "invalid deadzones",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
}

#[test]
fn a_malformed_curve_says_what_is_expected() {
    let err = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\ncurve = { exp = 0.3 }\n",
    ))
    .unwrap_err();
    assert!(
        err.to_string().contains("curve must be \"linear\""),
        "{err}"
    );
}

#[test]
fn merges_and_parts_read_and_write_back() {
    let text = header(
        "[[merge]]\nid = \"mg1\"\nname = \"Rudder\"\nfrom = [{ device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }, \
         { device = \"00000000-0000-0000-0000-000000000003\", axis = \"z\" }]\nhow = \"center-split\"\n\
         range = \"one-sided\"\n\
         [[stack]]\nfrom = { merge = \"mg1\" }\n[[stack.action]]\nto = { vjoy = 1, axis = \"z\" }\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"rx\" }\npart = [0, 50]\ndeadzone = { low_end = 0.1 }\n",
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.merges.len(), 1);
    assert_eq!(
        p.stacks[1].actions[0].part,
        Some((Travel(0.0), Travel(50.0)))
    );
    let written = write_profile(&p);
    assert!(written.contains("how = \"center-split\""), "{written}");
    assert!(written.contains("from = { merge = \"mg1\" }"), "{written}");
    assert!(written.contains("part = [0, 50]"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
    // `run` opens the merge's two devices, and the other stack's.
    assert_eq!(p.devices().len(), 3);
}

#[test]
fn merge_and_part_mistakes_are_explained() {
    let problems = |body: &str| match parse_profile(&header(body)) {
        Err(ConfigError::Invalid(p)) => p.join("\n"),
        other => panic!("{other:?}"),
    };
    let one = "[[merge]]\nid = \"mg2\"\nname = \"M\"\nfrom = [{ device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }]\nhow = \"sum\"\n";
    assert!(problems(one).contains("`from` lists two axes"));
    let same = "[[merge]]\nid = \"mg2\"\nname = \"M\"\nhow = \"max\"\nfrom = [{ device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }, \
                { device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }]\n";
    assert!(problems(same).contains("the same"));
    let button = "[[merge]]\nid = \"mg2\"\nname = \"M\"\nhow = \"sum\"\nfrom = [{ device = \"00000000-0000-0000-0000-000000000002\", button = 1 }, \
                  { device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }]\n";
    assert!(problems(button).contains("needs an axis"));
    let unknown = "[[stack]]\nfrom = { merge = \"mg3\" }\n[[stack.action]]\nto = { vjoy = 1, axis = \"z\" }\n";
    assert!(problems(unknown).contains("no merge \"mg3\""));
    let stick = "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n[[stack.action]]\n\
                 to = { vjoy = 1, axis = \"rx\" }\n";
    assert!(problems(&format!("{stick}part = [10, 5]\n")).contains("low below high"));
    assert!(
        problems(&format!(
            "{stick}part = [0, 100]\ndeadzone = {{ center = 0.1 }}\n"
        ))
        .contains("a part of an axis")
    );
    assert!(
        problems(&format!("{stick}part = [0, 100]\npreset = \"Soft\"\n"))
            .contains("used as a whole")
    );
    let on_button = "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n[[stack.action]]\n\
                     to = { vjoy = 1, button = 1 }\npart = [0, 100]\n";
    assert!(problems(on_button).contains("only apply to axis actions"));
}

#[test]
fn a_curves_softness_reads_and_writes_back() {
    let stick = "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
                 [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n";
    let text = header(&format!(
        "{stick}curve = {{ points = [[-1, -1], [0, 0], [1, 1]], softness = 0.4 }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let ActionKind::Axis { setup, .. } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    let Curve::Points(spline) = &setup.curve else {
        panic!()
    };
    assert_eq!(spline.softness(), 0.4);
    let written = write_profile(&p);
    assert!(written.contains("softness = 0.4"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
    // Left out when it's the default (fully round), and refused outside 0 … 1.
    let round = parse_profile(&header(&format!(
        "{stick}curve = {{ points = [[-1, -1], [1, 1]] }}\n"
    )))
    .unwrap();
    assert!(!write_profile(&round).contains("softness"));
    let err = parse_profile(&header(&format!(
        "{stick}curve = {{ points = [[-1, -1], [1, 1]], softness = 2 }}\n"
    )))
    .unwrap_err();
    assert!(
        err.to_string().contains("softness 2 must be in 0..1"),
        "{err}"
    );
    // `was_preset` only on an axis with its own setup.
    let err = parse_profile(&header(&format!(
        "{stick}preset = \"A\"\nwas_preset = \"B\"\n"
    )))
    .unwrap_err();
    assert!(err.to_string().contains("`was_preset` only goes"), "{err}");
}

#[test]
fn a_curves_center_lock_is_saved_only_when_off() {
    let stick = "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
                 [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n";
    let read = |curve: &str| parse_profile(&header(&format!("{stick}curve = {curve}\n")));
    let spline = |p: &crate::profile::Profile| match &p.stacks[0].actions[0].kind {
        ActionKind::Axis { setup, .. } => match &setup.curve {
            Curve::Points(s) => s.clone(),
            _ => panic!(),
        },
        _ => panic!(),
    };
    let on = read("{ points = [[-1, -1], [0, 0], [1, 1]] }").unwrap();
    assert!(spline(&on).center_locked());
    assert!(!write_profile(&on).contains("lock_center"));
    let off = read("{ points = [[-1, -1], [0, 0], [1, 1]], softness = 0.5, lock_center = false }")
        .unwrap();
    assert!(!spline(&off).center_locked());
    let written = write_profile(&off);
    assert!(
        written.contains("softness = 0.5, lock_center = false"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), off);
    assert!(read("{ points = [[-1, -1], [1, 1]], lock_center = 1 }").is_err());
    assert!(read("{ points = [[-1, -1], [1, 1]], wobble = 1 }").is_err());
}
