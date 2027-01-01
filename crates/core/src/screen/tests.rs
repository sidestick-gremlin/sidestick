use super::*;

const WHITE: Color = Color::rgb(255, 255, 255);
const BLUE: Color = Color::rgb(0, 0, 170);
const YELLOW: Color = Color::rgb(255, 255, 0);

#[test]
fn a_number_is_written_with_its_decimals_and_no_sign() {
    assert_eq!(digits(12, 0), "12");
    assert_eq!(digits(-12, 0), "12");
    assert_eq!(digits(125, 1), "12.5");
    assert_eq!(digits(5, 2), "0.05");
    assert_eq!(digits(-1200, 3), "1.200");
    assert_eq!(digits(i64::MIN, 0), "9223372036854775808");
}

/// The display's margin: 12 stays from 11.1 to 12.9, then the value rounded.
#[test]
fn a_number_stays_until_the_value_is_well_away() {
    assert_eq!(steady(None, 12.4), 12);
    for v in [11.11, 11.6, 12.0, 12.5, 12.89] {
        assert_eq!(steady(Some(12), v), 12, "{v}");
    }
    assert_eq!(steady(Some(12), 12.95), 13);
    assert_eq!(steady(Some(12), 11.05), 11);
    assert_eq!(steady(Some(12), 40.2), 40);
    // A click of one always shows, and both ends.
    for n in -100..100i64 {
        assert_eq!(steady(Some(n), (n + 1) as f64), n + 1);
        assert_eq!(steady(Some(n + 1), n as f64), n);
    }
}

/// A slow sweep shows every number once, going up and coming back; trembling round a half shows one.
#[test]
fn a_sweep_shows_every_number_and_a_tremble_one() {
    let mut drawn = None;
    let mut seen = Vec::new();
    for i in (0..=10_000).chain((0..=10_000).rev()) {
        let n = steady(drawn, f64::from(i) / 100.0);
        if drawn != Some(n) {
            seen.push(n);
        }
        drawn = Some(n);
    }
    let all: Vec<i64> = (0..=100).chain((0..100).rev()).collect();
    assert_eq!(seen, all);
    let mut drawn = Some(steady(None, 12.5));
    let first = drawn;
    for i in 0..1000 {
        drawn = Some(steady(drawn, if i % 2 == 0 { 12.2 } else { 12.8 }));
        assert_eq!(drawn, first);
    }
}

#[test]
fn a_text_with_no_color_reads_on_its_background() {
    let on = |name: &str| readable_on(name.parse().unwrap());
    for light in ["white", "yellow", "cyan", "green", "orange"] {
        assert_eq!(on(light), Color::OFF, "{light}");
    }
    for dark in [
        "off",
        "blue",
        "medium blue",
        "purple",
        "dim red",
        "dim green",
    ] {
        assert_eq!(on(dark), WHITE, "{dark}");
    }
}

/// On its key's light the words are black or white, whichever reads best; on a strip, on its own color.
#[test]
fn the_words_read_on_what_is_behind_them() {
    let show = |background| ScreenShow {
        face: Face::Text("Gear".into()),
        background,
        stays: None,
    };
    assert_eq!(show(None).colors(None), (WHITE, Color::OFF));
    assert_eq!(show(None).colors(Some(Color::OFF)), (WHITE, Color::OFF));
    assert_eq!(show(None).colors(Some(YELLOW)), (Color::OFF, YELLOW));
    assert_eq!(show(None).colors(Some(BLUE)), (WHITE, BLUE));
    assert_eq!(show(Some(YELLOW)).colors(None), (Color::OFF, YELLOW));
}

/// A strip's part comes back for what the user sees change, not for the size its number is made for.
#[test]
fn a_change_is_what_the_user_sees() {
    let show = |number, high, color| ScreenShow {
        face: Face::Value {
            source: Source::Input(crate::input::InputRef {
                device: crate::input::DeviceId::ZONES,
                control: crate::input::Control::Number(0),
            }),
            name: "Zoom".into(),
            unit: "%".into(),
            number: Some(number),
            plus: false,
            decimals: 0,
            widest: (0, high),
            look: crate::screen::ValueLook::Number,
            scale: crate::screen::Scale::of((0, high)),
            marks: Default::default(),
        },
        background: Some(color),
        stays: Some(Duration::from_millis(1500)),
    };
    let was = show(12, 100, WHITE);
    assert!(show(12, 1423, WHITE).says_as(&was));
    assert!(!show(13, 100, WHITE).says_as(&was));
    assert!(!show(12, 100, YELLOW).says_as(&was));
    let text = ScreenShow {
        face: Face::Text("Zoom".into()),
        ..was.clone()
    };
    assert!(!text.says_as(&was) && text.says_as(&text));
}

#[test]
fn a_new_one_starts_as_its_input_does() {
    let device = DeviceId(uuid::Uuid::from_u128(1));
    let input = |control| InputRef { device, control };
    let key = DeviceScreen {
        device,
        screen: ScreenId::Button(12),
    };
    let own = Screen::new(input(Control::Button(12)), Some(key));
    assert!(!own.shows.is_value() && own.again.is_none() && own.light == ScreenLight::default());
    let axis = Screen::new(input(Control::Axis(crate::input::Axis::Rz)), None);
    assert!(axis.shows.is_value());
    assert!(
        Screen::new(input(Control::Number(1)), None)
            .shows
            .is_value()
    );
    for c in [Control::Button(12), Control::Hat(1), Control::Value(1)] {
        assert!(Screen::new(input(c), None).fits(input(c)));
    }
    assert!(!axis.fits(input(Control::Button(1))), "no value there");
}

/// "This key" is the key's own light, a touch key's only; what its place has no use for goes.
#[test]
fn a_key_has_a_light_and_a_strip_a_color() {
    let device = DeviceId(uuid::Uuid::from_u128(1));
    let on = |screen| DeviceScreen { device, screen };
    let (key, strip) = (
        on(ScreenId::Button(12)),
        on(ScreenId::Strip(Side::Left, Third::Top)),
    );
    let led = key.light().unwrap();
    assert_eq!((led.device, led.led.to_string()), (device, "key:12".into()));
    assert_eq!(strip.light(), None);
    for n in [0, 8, 21, 300] {
        assert_eq!(on(ScreenId::Button(n)).light(), None, "{n}");
    }
    let line = LedLine::Show {
        targets: vec![crate::profile::LedTarget::THIS_KEY],
        show: crate::led::LedState::Solid(YELLOW),
    };
    let full = |on, again: Option<&str>| {
        let mut s = Screen {
            again: again.map(str::to_string),
            light: ScreenLight {
                lines: vec![line.clone()],
                off: vec![line.clone()],
                ..ScreenLight::default()
            },
            background: Some(BLUE),
            shows: Shows::Text("a".into()),
            ..Screen::new(
                InputRef {
                    device,
                    control: Control::Button(12),
                },
                Some(on),
            )
        };
        s.tidy();
        (s.light.lines.len(), s.light.off.len(), s.background)
    };
    assert_eq!(full(key, Some("b")), (1, 1, None));
    assert_eq!(full(key, None), (0, 1, None));
    assert_eq!(full(strip, Some("b")), (0, 0, Some(BLUE)));
}

/// Pointed at a strip's part, a key's look that has no room there becomes the plain one.
#[test]
fn a_look_follows_its_place() {
    let at = InputRef {
        device: DeviceId::ZONES,
        control: Control::Axis(crate::input::Axis::X),
    };
    let mut s = Screen::new(at, None);
    s.on = Some(DeviceScreen {
        device: DeviceId::ZONES,
        screen: ScreenId::Strip(Side::Left, Third::Top),
    });
    let mut tidied = |shows| {
        s.shows = shows;
        s.tidy();
        s.shows.clone()
    };
    let with = |to| {
        let mut shows = Shows::value("Trim", false);
        if let Shows::Value { look, .. } = &mut shows {
            *look = to;
        }
        shows
    };
    assert_eq!(tidied(with(ValueLook::Ring)), with(ValueLook::Number));
    assert_eq!(tidied(with(ValueLook::Bar)), with(ValueLook::Bar));
    let icon = Shows::Icon {
        icon: "gear".parse().unwrap(),
        name: "Gear".into(),
    };
    assert_eq!(tidied(icon), Shows::Text("Gear".into()));
    let picture = Shows::Picture {
        picture: OwnPicture::of("gear.png", b""),
        second: None,
        name: "Gear".into(),
    };
    assert_eq!(tidied(picture), Shows::Text("Gear".into()));
}

/// The second picture goes with the second text. Nothing to light inside one.
#[test]
fn a_second_picture_is_the_second_texts() {
    let at = InputRef {
        device: DeviceId::ZONES,
        control: Control::Button(1),
    };
    let [up, down] = ["up.png", "down.png"].map(|f| OwnPicture::of(f, f.as_bytes()));
    let mut s = Screen::new(at, None);
    s.shows = Shows::Picture {
        picture: up.clone(),
        second: Some(down.clone()),
        name: String::new(),
    };
    s.again = Some(String::new());
    s.tidy();
    assert_eq!(s.shows.pictures().collect::<Vec<_>>(), [&up, &down]);
    assert!(s.fits(at) && !s.shows.has_data());
    s.again = None;
    s.tidy();
    assert_eq!(s.shows.pictures().collect::<Vec<_>>(), [&up]);
    assert_eq!(Shows::Text("Gear".into()).pictures().count(), 0);
}
