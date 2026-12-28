use super::*;
use sidestick_core::bindings::{Bindings, Fingerprint};
use sidestick_core::calibration::AxisSetupState;
use sidestick_core::input::Axis;

const PROFILE: &str = r#"
format = 1

[profile]
name = "Test"

[[device]]
id = "STICK"

[[device]]
id = "THROTTLE"

[[stack]]
from = { device = "STICK", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack]]
from = { device = "THROTTLE", button = 1 }
when = [{ device = "STICK", button = 3 }]

[[stack.action]]
to = { vjoy = 2, button = 1 }
"#;

fn fingerprint(name: &str, serial: &str) -> Fingerprint {
    Fingerprint {
        vid: 0x3344,
        pid: 0x0001,
        name: name.into(),
        serial: Some(serial.into()),
        interface: None,
        path: None,
        axes: vec![Axis::X, Axis::Y],
        buttons: 10,
        hats: 0,
    }
}

/// An app folder: two devices bound (the stick calibrated), a profile using both, the profile's archive holding the
/// stick's parked stacks, a capture of each, `checkup.toml` and `health.toml`.
fn setup(name: &str) -> (PathBuf, DeviceId, DeviceId) {
    let app = std::env::temp_dir().join(format!("sidestick-forget-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&app);
    std::fs::create_dir_all(app.join("profiles")).unwrap();
    std::fs::create_dir_all(app.join("captures")).unwrap();
    let mut b = Bindings::default();
    let stick = b.add("Stick".into(), fingerprint("Stick", "A1"));
    let throttle = b.add("Throttle".into(), fingerprint("Throttle", "T1"));
    b.devices[0]
        .calibration
        .insert(Axis::X, AxisSetupState::Skipped);
    std::fs::write(app.join("bindings.toml"), write_bindings(&b)).unwrap();
    let text = PROFILE
        .replace("STICK", &stick.0.to_string())
        .replace("THROTTLE", &throttle.0.to_string());
    let profile = app.join("profiles").join("test.toml");
    std::fs::write(&profile, &text).unwrap();
    let parsed = sidestick_core::config::parse_profile(&text).unwrap();
    let mut archive = sidestick_core::park::Archive::default();
    archive.put(sidestick_core::park::park(&parsed, stick, "2026-12-10").1);
    std::fs::write(
        app.join("profiles").join("test.parked"),
        sidestick_core::park::write_archive(&archive),
    )
    .unwrap();
    for (file, id) in [("capture-1.csv", stick), ("capture-2.csv", throttle)] {
        std::fs::write(
            app.join("captures").join(file),
            format!("# device {}\nms\n", id.0),
        )
        .unwrap();
    }
    std::fs::write(app.join("checkup.toml"), "# checkup\n").unwrap();
    std::fs::write(app.join("health.toml"), "# health\n").unwrap();
    (app, stick, throttle)
}

/// Every file under `dir`, with its bytes, `deleted\` aside.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "deleted") {
                    walk(&p, out);
                }
            } else {
                out.push((p.clone(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

#[derive(Default)]
struct Fake {
    forgot: Vec<BaselineKey>,
    fail: bool,
    put_back: bool,
    /// Its put-back fails (a store not written back).
    put_back_fails: bool,
}

impl Stores for Fake {
    fn forget(&mut self, keys: &[BaselineKey]) -> Result<(), String> {
        if self.fail {
            return Err("health.toml not readable now".into());
        }
        self.forgot = keys.to_vec();
        Ok(())
    }
    fn put_back(&mut self) -> bool {
        self.put_back = true;
        !self.put_back_fails
    }
}

fn plain(path: &Path, text: &str) -> io::Result<()> {
    std::fs::write(path, text)
}

#[test]
fn the_plan_counts_what_goes_and_what_stays() {
    let (app, stick, throttle) = setup("plan");
    let plan = plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
    let v = plan.view();
    assert_eq!(v.name, "Stick");
    assert_eq!(v.profiles.len(), 1);
    assert_eq!(
        (v.profiles[0].profile.as_str(), v.profiles[0].stacks),
        ("Test", 1)
    );
    assert_eq!((v.parked, v.stays, v.captures), (1, 1, 1));
    assert!(v.calibrated && !v.plugged && v.unread.is_empty());
    let mut fake = Fake::default();
    let copy = apply(&app, &plan, "2026-12-10_12-00-00", &mut plain, &mut fake).unwrap();
    // The stick is named only where the dialog said it stays (the throttle's condition).
    let id = stick.0.to_string();
    let profile = std::fs::read_to_string(app.join("profiles").join("test.toml")).unwrap();
    assert_eq!(profile.matches(&id).count(), v.stays);
    let parked = std::fs::read_to_string(app.join("profiles").join("test.parked")).unwrap();
    assert!(!parked.contains(&id));
    let bindings = crate::bindings::load(&app.join("bindings.toml")).unwrap();
    assert!(bindings.get(stick).is_none() && bindings.get(throttle).is_some());
    assert!(bindings.units.is_empty(), "its unit's calibration goes too");
    assert!(!app.join("captures").join("capture-1.csv").exists());
    assert!(app.join("captures").join("capture-2.csv").exists());
    assert!(fake.forgot.contains(&BaselineKey::Place(stick)));
    // The copy holds every file as it was, at its place, and a restore takes it.
    let was = std::fs::read(copy.join("captures").join("capture-1.csv")).unwrap();
    assert!(String::from_utf8(was).unwrap().contains(&id));
    for rel in [
        "bindings.toml",
        "profiles/test.toml",
        "profiles/test.parked",
        "checkup.toml",
        "health.toml",
    ] {
        assert!(copy.join(rel).exists(), "{rel}");
        let under = copy.strip_prefix(&app).unwrap().join(rel);
        assert!(
            sidestick_core::restore_check::ours(&under),
            "{}",
            under.display()
        );
    }
    let _ = std::fs::remove_dir_all(&app);
}

/// A write failing at each step in turn: every file comes back as it was.
#[test]
fn a_failure_halfway_changes_nothing() {
    for fail_at in 0..3 {
        let (app, stick, _) = setup(&format!("fail{fail_at}"));
        let before = snapshot(&app);
        let plan = plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
        let mut n = 0;
        let mut failing = |path: &Path, text: &str| {
            n += 1;
            match n > fail_at {
                true => Err(io::Error::other("disk full")),
                false => std::fs::write(path, text),
            }
        };
        let e = apply(&app, &plan, "s", &mut failing, &mut Fake::default()).unwrap_err();
        assert!(e.ends_with("nothing changed"), "{e}");
        assert_eq!(snapshot(&app), before, "failing at write {fail_at}");
        assert!(
            !app.join("deleted").exists(),
            "no safety copy left of nothing removed"
        );
        let _ = std::fs::remove_dir_all(&app);
    }
    let (app, stick, _) = setup("stores");
    let before = snapshot(&app);
    let plan = plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
    let mut fake = Fake {
        fail: true,
        ..Default::default()
    };
    assert!(apply(&app, &plan, "s", &mut plain, &mut fake).is_err());
    assert!(fake.put_back, "what the stores took is put back");
    assert_eq!(snapshot(&app), before);
    assert!(!app.join("deleted").exists());
    let _ = std::fs::remove_dir_all(&app);
}

/// The put-back failing too: the safety copy stays, and the error says where it is (not "nothing changed").
#[test]
fn a_put_back_failing_keeps_the_copy_and_names_it() {
    let (app, stick, _) = setup("put_back");
    let plan = plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
    let mut fake = Fake {
        fail: true,
        put_back_fails: true,
        ..Default::default()
    };
    let e = apply(&app, &plan, "s", &mut plain, &mut fake).unwrap_err();
    let copy = app.join("deleted").join("stick s");
    assert!(!e.contains("nothing changed"), "{e}");
    assert!(e.contains(&copy.display().to_string()), "{e}");
    assert!(copy.join("bindings.toml").exists());
    let _ = std::fs::remove_dir_all(&app);

    // A file that can't come back (its copy gone): the same.
    let (app, stick, _) = setup("file_back");
    let p = super::plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
    let copy = app.join("deleted").join("stick s");
    let first = p.writes[0].0.strip_prefix(&app).unwrap().to_path_buf();
    let mut n = 0;
    let mut failing = |path: &Path, text: &str| {
        n += 1;
        if n == 1 {
            return std::fs::write(path, text);
        }
        std::fs::remove_file(copy.join(&first)).unwrap();
        Err(io::Error::other("disk full"))
    };
    let e = apply(&app, &p, "s", &mut failing, &mut Fake::default()).unwrap_err();
    assert!(!e.contains("nothing changed"), "{e}");
    assert!(e.contains(&copy.display().to_string()), "{e}");
    let _ = std::fs::remove_dir_all(&app);
}

#[test]
fn a_profile_not_readable_is_said() {
    let (app, stick, _) = setup("unread");
    std::fs::write(app.join("profiles").join("broken.toml"), "not = [a profile").unwrap();
    let plan = plan(&app, &app.join("bindings.toml"), stick, false).unwrap();
    assert_eq!(plan.view().unread, ["broken.toml"]);
    let _ = std::fs::remove_dir_all(&app);
}
