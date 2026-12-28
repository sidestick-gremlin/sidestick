//! Runs the device setup's analysis on a recorded capture (`%APPDATA%\SideStick\captures\capture-<date>.csv`, written
//! by the app during a device's setup): what the results screen found, per axis, in % of travel. A dev tool for tuning
//! the thresholds against real devices.
//!
//! ```text
//! cargo run -p sidestick-core --example analyze_capture -- <capture.csv>
//! ```

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::calibration::{Capture, Choices, analyze, rest_without_spikes, touched};
use sidestick_core::input::Axis;

fn pct(v: f64) -> String {
    format!("{:.2} %", (v + 1.0) * 50.0)
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: analyze_capture <capture.csv>");
        std::process::exit(2);
    };
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("can't read {path}: {e}");
        std::process::exit(1);
    });
    let mut axes: BTreeMap<String, Capture> = BTreeMap::new();
    for line in text.lines() {
        // Hands off started again after a touch (the app marks it): its last try only.
        if line.starts_with("# hands off again") {
            axes.values_mut().for_each(|c| c.rest.clear());
            continue;
        }
        if line.starts_with('#') || line.starts_with("ms,") {
            continue;
        }
        let f: Vec<&str> = line.split(',').collect();
        let (Some(ms), Some(phase), Some(axis), Some(v)) = (
            f.first().and_then(|s| s.parse::<u64>().ok()),
            f.get(1).and_then(|s| s.parse::<u8>().ok()),
            f.get(2),
            f.get(3).and_then(|s| s.parse::<f64>().ok()),
        ) else {
            continue;
        };
        let c = axes.entry((*axis).to_string()).or_default();
        let sample = (Duration::from_millis(ms), v);
        match phase {
            1 => c.rest.push(sample),
            2 => c.limits.push(sample),
            3 => c.let_go.push(sample),
            4 => c.slow.push(sample),
            _ => {}
        }
    }
    // Hands off's spikes left out, the axes together, as the app does (DESIGN.md "Live health", point 11). The axes
    // as the file names them (`Ry`, `Slider0`), matched by their debug names.
    let named: BTreeMap<Axis, String> = (Axis::ALL.iter())
        .map(|&a| (a, format!("{a:?}")))
        .filter(|(_, n)| axes.contains_key(n))
        .collect();
    let rests = (named.iter())
        .map(|(&a, n)| (a, axes[n].rest.clone()))
        .collect();
    let clean = rest_without_spikes(&rests);
    let still = touched(&clean);
    for a in &still {
        println!(
            "{a:?}: touched during hands off: asked again, or at the third try analyzed without a rest (H22), as here"
        );
    }
    for (a, mut kept) in clean {
        if still.contains(&a) {
            kept.clear();
        }
        let c = axes.get_mut(&named[&a]).unwrap();
        if kept.len() != c.rest.len() {
            println!(
                "{a:?}: {} spike readings left out of hands off",
                c.rest.len() - kept.len()
            );
        }
        c.rest = kept;
    }
    for (axis, c) in &axes {
        let Some(f) = analyze(c) else {
            println!("{axis:8} not measured");
            continue;
        };
        let cal = f.suggest(&Choices {
            jump: f.has_jump(),
            filter: f.noisy(),
            ..Choices::all()
        });
        let (b0, b1) = cal.band();
        println!(
            "{axis:8} {:?}  rest {} .. {}  noise ±{:.3} %  ends {} .. {}  band {} .. {}  jump {:?}  held center {}  filter {:.3} %",
            f.kind,
            pct(f.rest.0),
            pct(f.rest.1),
            f.noise * 50.0,
            pct(f.ends.0),
            pct(f.ends.1),
            pct(b0),
            pct(b1),
            (f.jump.0.map(pct), f.jump.1.map(pct)),
            f.held_center,
            cal.filter() * 50.0,
        );
    }
}
