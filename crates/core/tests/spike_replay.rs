//! Live health's spike watch replayed on a real recording (`sidestick record`'s CSV, COMMANDS.md): run by hand on the
//! PC, the recordings stay outside the repo (their header holds the device's USB path):
//!
//! `$env:SPIKE_REPLAY = "target\cmp\bump-after-warbrd.csv"; cargo test -p sidestick-core --test spike_replay -- --ignored --nocapture`
//!
//! Prints each axis's counts, watched then filtered (every axis), and what the filter let the engine read at most
//! away from the axis's last reading.

use std::time::Duration;

use sidestick_core::health::{HOLD_MARGIN, SpikeWatch, TICKS_HELD, tick_of};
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

#[test]
#[ignore = "by hand, on a recording outside the repo"]
fn replay() {
    let path = std::env::var("SPIKE_REPLAY").expect("SPIKE_REPLAY: a `sidestick record` CSV");
    let (watched, reports) = read(&path);
    let tick = tick_of(Some(500));
    println!(
        "{path}: {} reports, tick {tick:?}, held {TICKS_HELD} ticks + {HOLD_MARGIN:?} at most",
        reports.len()
    );
    for filter in [false, true] {
        let mut w = SpikeWatch::new(watched.iter().map(|&a| (a, filter)), tick);
        let mut worst = [0.0f64; 8];
        let mut last: Vec<Option<f64>> = vec![None; 8];
        for (t, values) in &reports {
            // As the run loop: a wake just before this report (a held jump past its deadline passes there), then the
            // report's own wake, the report read before the deadline.
            w.at_wake(t.saturating_sub(Duration::from_micros(1)), None);
            w.at_wake(*t, Some(values));
            for (k, &(a, v)) in values.iter().enumerate() {
                let read = w.pass(a, v);
                if let Some(before) = last[k] {
                    worst[k] = worst[k].max((read - before).abs());
                }
                last[k] = Some(read);
            }
        }
        println!("  {}:", if filter { "filtered" } else { "watched" });
        for (k, (a, c)) in w.counts().enumerate() {
            println!(
                "    {a:?}: {c:?}, biggest step read {:.1} % of the travel",
                worst[k] * 50.0
            );
        }
    }
}
/// A `sidestick record` CSV: its axes, then each report's time and every axis's reading on -1 … 1.
#[allow(clippy::type_complexity)]
fn read(path: &str) -> (Vec<Axis>, Vec<(Duration, Vec<(Axis, f64)>)>) {
    let text = std::fs::read_to_string(path).expect("the recording reads");
    let mut axes: Vec<(Option<Axis>, f64, f64)> = Vec::new();
    let mut reports = Vec::new();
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
        let values = axes
            .iter()
            .zip(&now)
            .filter_map(|((a, _, _), v)| Some(((*a)?, (*v)?)))
            .collect();
        reports.push((Duration::from_micros(us), values));
    }
    (axes.iter().filter_map(|a| a.0).collect(), reports)
}

/// How long a touch keeps its input lit (`sidestick_gui::device`'s `LIT_FOR`): a leaked spike's touch within it of a
/// real one shows nothing new.
const LIT_FOR: Duration = Duration::from_millis(1500);

/// H20: a recording read **at the finder's pace while Off** (8 ms on the device view, 20 ms on home, and between),
/// each read seeing the device's latest report, as DirectInput's state does, every read fed to the filter as a report
/// (only Ry treated). With `SPIKE_INJECT=n`, a one-report spike on Ry every nth report (to the far end), for a
/// recording in use without any: what leaks through while the other axes move.
///
/// Prints, raw then filtered: the reads where Ry jumped 30 % or more from the read before (a blink in the live views)
/// and its touches (the finder's test, 15 % from its reference). With spikes injected, the leaks: Ry touches the
/// clean recording doesn't have; **visible** on the device view when Ry had no real touch in the `LIT_FOR` before,
/// on home when the device had none on any axis. Each pace from every start offset, a millisecond apart, summed.
///
/// `$env:SPIKE_REPLAY = "target\cmp\bump-after-warbrd.csv"; cargo test -p sidestick-core --test spike_replay -- --ignored --nocapture at_the_finders_pace`
#[test]
#[ignore = "by hand, on a recording outside the repo"]
fn at_the_finders_pace() {
    let path = std::env::var("SPIKE_REPLAY").expect("SPIKE_REPLAY: a `sidestick record` CSV");
    let (watched, clean) = read(&path);
    let inject: usize = std::env::var("SPIKE_INJECT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let mut reports = clean.clone();
    if inject > 0 {
        let mut n = 0;
        for (k, (_, values)) in reports.iter_mut().enumerate() {
            if k % inject == inject / 2
                && let Some(v) = values.iter_mut().find(|v| v.0 == Axis::Ry)
            {
                v.1 = if v.1 >= 0.0 { -1.0 } else { 1.0 };
                n += 1;
            }
        }
        println!("{path}: {n} spikes injected on Ry");
    }
    let ry = watched.iter().position(|&a| a == Axis::Ry).expect("an Ry");
    for pace_ms in [8u64, 10, 12, 16, 20] {
        let (mut raw_blinks, mut blinks, mut leaks, mut on_device, mut on_home) = (0, 0, 0, 0, 0);
        for offset in 0..pace_ms {
            let pace = (
                Duration::from_millis(offset),
                Duration::from_millis(pace_ms),
            );
            raw_blinks += walk(&reports, pace, false).0;
            let (b, touches) = walk(&reports, pace, true);
            blinks += b;
            if inject == 0 {
                continue;
            }
            let (_, real) = walk(&clean, pace, true);
            for &(t, i) in touches.iter().filter(|&&(_, i)| i == ry) {
                if real.contains(&(t, i)) {
                    continue;
                }
                leaks += 1;
                let lit = |&&(r, _): &&(Duration, usize)| r <= t && t - r < LIT_FOR && r != t;
                let lit_before = |j: Option<usize>| {
                    real.iter()
                        .filter(lit)
                        .any(|&(_, k)| j.is_none_or(|j| j == k))
                };
                on_device += u32::from(!lit_before(Some(ry)));
                on_home += u32::from(!lit_before(None));
            }
        }
        println!(
            "  {pace_ms} ms: Ry blinks raw {raw_blinks}, filtered {blinks}; leaked touches {leaks}, visible on the \
             device view {on_device}, on home {on_home}"
        );
    }
}

/// One read every `pace.1` from `pace.0`: Ry's blinks (a jump of 30 % between two reads)
/// and each touch, every axis (when, which axis).
fn walk(
    reports: &[(Duration, Vec<(Axis, f64)>)],
    (offset, pace): (Duration, Duration),
    filter: bool,
) -> (u32, Vec<(Duration, usize)>) {
    let mut w = SpikeWatch::new([(Axis::Ry, true)], tick_of(Some(500)));
    let (mut last, mut reference) = ([None::<f64>; 8], [None::<f64>; 8]);
    let (mut blinks, mut touches) = (0, Vec::new());
    let end = reports.last().map_or(Duration::ZERO, |r| r.0);
    let (mut k, mut t) = (0, offset);
    while t <= end {
        while k + 1 < reports.len() && reports[k + 1].0 <= t {
            k += 1;
        }
        let values = &reports[k].1;
        if filter {
            w.at_wake(t, Some(values));
        }
        for (i, &(a, raw)) in values.iter().enumerate() {
            let v = if filter { w.pass(a, raw) } else { raw };
            if a == Axis::Ry && last[i].is_some_and(|l| (v - l).abs() >= 0.6) {
                blinks += 1;
            }
            last[i] = Some(v);
            match reference[i] {
                None => reference[i] = Some(v),
                Some(r) if (v - r).abs() >= 0.3 => {
                    touches.push((t, i));
                    reference[i] = Some(v);
                }
                _ => {}
            }
        }
        t += pace;
    }
    (blinks, touches)
}
