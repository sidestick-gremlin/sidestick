use super::*;

/// A real PC's report, 2026-11-11 (`vJoyConfig -t -c 1 2 3` on vJoy 2.1.9), header and blank lines included.
const REPORT: &str = "Product ID: vJoy - Virtual Joystick
Manufacturer ID: Shaul Eizikovich
Version Number: 2.1.9

vJoyConfig 1 -f -a X Y Z Rx Ry Rz Sl0 Sl1 -b 125  -e all

vJoyConfig 2 -f -a X Y Z Rx Ry Rz Sl0 Sl1 -b 126

vJoyConfig 3 -f -a X Y Z Rx Ry Rz Sl0 Sl1 -b 127
";

#[test]
fn the_report_reads_back_each_device() {
    let devices = parse_report(REPORT).unwrap();
    let ids: Vec<u8> = devices.iter().map(|(id, _)| id.0).collect();
    assert_eq!(ids, [1, 2, 3]);
    let (_, one) = &devices[0];
    assert_eq!(one.axes, Axis::ALL);
    assert_eq!((one.buttons, one.hats), (125, 0));
    assert_eq!(one.effects, ["all"]);
    assert!(devices[1].1.effects.is_empty());
    // Hats of both kinds, some axes, vJoy's defaults when a flag is missing.
    let devices =
        parse_report("vJoyConfig 4 -a x rz sl1 -b 32 -s 2\nvJoyConfig 5 -p 4\nvJoyConfig 6")
            .unwrap();
    assert_eq!(devices[0].1.axes, [Axis::X, Axis::Rz, Axis::Slider1]);
    assert_eq!(
        (devices[0].1.hats, devices[0].1.hat_kind),
        (2, HatKind::Discrete)
    );
    assert_eq!(
        (devices[1].1.hats, devices[1].1.hat_kind),
        (4, HatKind::Continuous)
    );
    assert_eq!((devices[2].1.axes.len(), devices[2].1.buttons), (8, 8));
    // A line it can't read stops it: better than changing vJoy on a wrong reading.
    assert!(parse_report("vJoyConfig 1 -a X W").is_err());
    assert!(parse_report("vJoyConfig 17 -b 8").is_err());
    assert!(parse_report("vJoyConfig 2 -q").is_err());
}

#[test]
fn a_device_written_reads_back_the_same() {
    for (id, setup) in parse_report(REPORT).unwrap() {
        let line = format!(
            "vJoyConfig {}",
            create_args(id, &setup, false, &[id]).unwrap().join(" ")
        );
        assert_eq!(parse_report(&line).unwrap(), [(id, setup)], "{line}");
    }
    let full = full_size(&[125, 126, 127]).unwrap();
    assert_eq!(
        create_args(VJoyId(4), &full, true, &[VJoyId(4)])
            .unwrap()
            .join(" "),
        "4 -f -l -a X Y Z Rx Ry Rz Sl0 Sl1 -b 128 -p 4"
    );
}

#[test]
fn a_new_device_takes_the_most_buttons_nobody_has() {
    // A PC with 125, 126, 127 → 128; then 124.
    assert_eq!(buttons_for_new(&[125, 126, 127]), Some(128));
    assert_eq!(buttons_for_new(&[125, 126, 127, 128]), Some(124));
    assert_eq!(buttons_for_new(&[]), Some(128));
    let all: Vec<u16> = (1..=128).collect();
    assert_eq!(buttons_for_new(&all), None);
    assert_eq!(
        next_free(&[VJoyId(1), VJoyId(2), VJoyId(4)]),
        Some(VJoyId(3))
    );
    let every: Vec<VJoyId> = (1..=16).map(VJoyId).collect();
    assert_eq!(next_free(&every), None);
}

#[test]
fn vjoy_2_2_2_reports_8_more_axes_kept_as_they_are() {
    // A PC after the upgrade to the fork's 2.2.2.0: vJoy's default device.
    let line = "vJoyConfig 1 -f -a X Y Z Rx Ry Rz Sl0 Sl1 Wheel Accelerator Brake Clutch Steering Aileron \
                Rudder Throttle -b 8 ";
    let devices = parse_report(line).unwrap();
    let (id, setup) = &devices[0];
    assert_eq!(setup.axes, Axis::ALL, "the 8 we drive");
    assert_eq!(setup.extra_axes.len(), 8);
    assert_eq!(setup.layout().axes.len(), 8, "the pre-map counts ours only");
    // Written back as they were.
    let again = format!(
        "vJoyConfig {}",
        create_args(*id, setup, false, &[*id]).unwrap().join(" ")
    );
    assert_eq!(parse_report(&again).unwrap(), devices);
}

#[test]
fn a_device_is_made_only_where_vjoy_says_none_is() {
    // `vJoyConfig -t` on a real PC with vJoy 2.2.2.0, tabs as it prints them.
    let text = "Version Number: 2.2.2.0\n\nDevice 1:\tStatus: FREE\nDevice 2:\tStatus: MISSING\n\
                Device 3:\tStatus: OWN\nDevice 4:\tStatus: MISSING\n";
    let status = parse_status(text);
    assert_eq!(status.len(), 4);
    let free = missing(&status);
    assert_eq!(free, [VJoyId(2), VJoyId(4)]);
    let full = full_size(&[8]).unwrap();
    // Never over a live device, whatever the caller asks.
    assert_eq!(create_args(VJoyId(1), &full, false, &free), None);
    assert_eq!(create_args(VJoyId(3), &full, false, &free), None);
    // Where it's missing: forced, an old key can outlive its device after an upgrade.
    assert_eq!(
        create_args(VJoyId(2), &full, false, &free).unwrap()[..2],
        ["2", "-f"]
    );
}

#[test]
fn a_device_set_up_here_only_grows() {
    // vJoy 2.2.2.0's default device: 16 axes, 8 buttons, no hat. Others: 128 taken.
    let report = "vJoyConfig 1 -f -a X Y Z Rx Ry Rz Sl0 Sl1 Wheel Accelerator Brake Clutch Steering Aileron \
                  Rudder Throttle -b 8 -e all";
    let (id, now) = parse_report(report).unwrap().remove(0);
    let big = grown(&now, &[128]).unwrap();
    // Its extra axes and force feedback kept, 4 continuous hats, the most buttons free.
    assert_eq!(
        (big.buttons, big.hats, big.hat_kind),
        (127, 4, HatKind::Continuous)
    );
    assert_eq!(
        (big.extra_axes.len(), &big.effects[..]),
        (8, &["all".to_string()][..])
    );
    assert!(grows(&now, &big));
    assert!(!grows(&big, &now));
    // Full size already: nothing to do; a device with more buttons than what's free keeps them.
    assert_eq!(grown(&big, &[128]), None);
    let discrete = VJoySetup {
        axes: Axis::ALL.to_vec(),
        buttons: 126,
        hats: 1,
        hat_kind: HatKind::Discrete,
        ..VJoySetup::default()
    };
    let g = grown(&discrete, &[127, 128]).unwrap();
    assert_eq!((g.buttons, g.hats, g.hat_kind), (126, 4, HatKind::Discrete));
    // Only where vJoy says the device is there, only up.
    assert_eq!(grow_args(id, &now, &big, false, &[]), None);
    assert_eq!(grow_args(id, &big, &now, false, &[id]), None);
    let args = grow_args(id, &now, &big, true, &[id]).unwrap();
    assert_eq!(args[..3], ["1", "-f", "-l"]);
    assert!(args.contains(&"Throttle".to_string()) && args.ends_with(&["-e".into(), "all".into()]));
    // Written again as it is: only where it's there.
    assert_eq!(keep_args(id, &now, true, &[]), None);
    assert_eq!(keep_args(id, &now, false, &[id]).unwrap()[..2], ["1", "-f"]);
}
