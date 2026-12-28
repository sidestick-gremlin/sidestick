//! The calibration's hands off (DESIGN.md "Live health", point 11) on real data, run by hand on the PC (the files stay
//! outside the repo):
//!
//! `$env:REST_CAPTURES = "target\caps"; cargo test -p sidestick-core --test rest_replay -- --ignored --nocapture captures`
//! (the setup's captures, `%APPDATA%\SideStick\captures` copied): each one's hands off, each axis's spread raw, then
//! its spikes left out, and whether it reads as touched.
//!
//! `$env:REST_RECORDING = "target\cmp\after-3-warbrd.csv"; cargo test -p sidestick-core --test rest_replay -- --ignored --nocapture recording`
//! (a `sidestick record` CSV with spikes): polled as the capture (every 8 ms) and as the measure (every 0.5 ms), the
//! same.

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::calibration::{Sample, TOUCHED, rest_without_spikes, touched};
use sidestick_core::input::Axis;

fn axis(name: &str) -> Option<Axis> {
    Some(match name {
        "X" => Axis::X,
        "Y" => Axis::Y,
        "Z" => Axis::Z,
        "Rx" => Axis::Rx,
        "Ry" => Axis::Ry,
        "Rz" => Axis::Rz,
        "Slider" | "Slider0" => Axis::Slider0,
        "Dial" | "Slider1" => Axis::Slider1,
        _ => return None,
    })
}

fn spread(s: &[Sample]) -> f64 {
    let v = s.iter().map(|x| x.1);
    v.clone().fold(f64::NEG_INFINITY, f64::max) - v.fold(f64::INFINITY, f64::min)
}

fn show(rests: &BTreeMap<Axis, Vec<Sample>>) {
    let clean = rest_without_spikes(rests);
    let t = touched(&clean);
    for (a, raw) in rests {
        let c = &clean[a];
        println!(
            "    {a:?}: {} readings, spread {:.4} → {:.4} ({} left out){}",
            raw.len(),
            spread(raw),
            spread(c),
            raw.len() - c.len(),
            if t.contains(a) { "  TOUCHED" } else { "" }
        );
    }
}

#[test]
#[ignore = "by hand, on captures outside the repo"]
fn captures() {
    let dir =
        std::env::var("REST_CAPTURES").expect("REST_CAPTURES: a folder of the setup's captures");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    println!("touched past {TOUCHED} raw");
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut rests: BTreeMap<Axis, Vec<Sample>> = BTreeMap::new();
        for line in text.lines() {
            // Hands off started again after a touch (the app marks it): its last try only.
            if line.starts_with("# hands off again") {
                rests.clear();
                continue;
            }
            if line.starts_with('#') || line.starts_with("ms,") {
                continue;
            }
            let c: Vec<&str> = line.split(',').collect();
            if c.len() == 4
                && c[1] == "1"
                && let (Ok(ms), Some(a), Ok(v)) =
                    (c[0].parse::<u64>(), axis(c[2]), c[3].parse::<f64>())
            {
                rests
                    .entry(a)
                    .or_default()
                    .push((Duration::from_millis(ms), v));
            }
        }
        if rests.is_empty() {
            continue;
        }
        println!("{}:", path.file_name().unwrap().to_string_lossy());
        show(&rests);
    }
}

#[test]
#[ignore = "by hand, on a recording outside the repo"]
fn recording() {
    let path = std::env::var("REST_RECORDING").expect("REST_RECORDING: a `sidestick record` CSV");
    let text = std::fs::read_to_string(&path).expect("the recording reads");
    let mut axes: Vec<(Option<Axis>, f64, f64)> = Vec::new();
    let mut reports: Vec<(Duration, Vec<Option<f64>>)> = Vec::new();
    let mut now: Vec<Option<f64>> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("# axis ") {
            let name = rest.split(':').next().unwrap();
            let logical = rest.split("logical ").nth(1).unwrap();
            let mut ends = logical
                .split(" .. ")
                .map(|s| s.trim().parse::<f64>().unwrap());
            axes.push((axis(name), ends.next().unwrap(), ends.next().unwrap()));
            now.push(None);
            continue;
        }
        if line.starts_with('#') || line.starts_with("us,") || line.is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(',').collect();
        let us: u64 = cells[0].parse().unwrap();
        for (i, (_, lo, hi)) in axes.iter().enumerate() {
            if let Ok(raw) = cells[3 + i].parse::<f64>() {
                now[i] = Some((raw - lo) / (hi - lo) * 2.0 - 1.0);
            }
        }
        reports.push((Duration::from_micros(us), now.clone()));
    }
    println!("{path}: {} reports", reports.len());
    for step_us in [8000u64, 500] {
        // A poll every `step_us`: each axis as the device's last report left it.
        let end = reports.last().unwrap().0;
        let mut rests: BTreeMap<Axis, Vec<Sample>> = BTreeMap::new();
        let mut k = 0;
        let mut t = reports[0].0;
        while t <= end {
            while k + 1 < reports.len() && reports[k + 1].0 <= t {
                k += 1;
            }
            for (i, (a, _, _)) in axes.iter().enumerate() {
                if let (Some(a), Some(v)) = (a, reports[k].1[i]) {
                    rests.entry(*a).or_default().push((t, v));
                }
            }
            t += Duration::from_micros(step_us);
        }
        println!("  polled every {} µs:", step_us);
        show(&rests);
    }
}
