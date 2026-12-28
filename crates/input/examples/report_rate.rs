//! How often each device sends data, all devices at once for 10 s: move some of them meanwhile
//! (`cargo run -p sidestick-input --example report_rate`).

#[cfg(windows)]
fn main() {
    use sidestick_input::directinput::{DirectInput, Woke, wait_any};
    use sidestick_input::{InputBackend, InputDevice};
    use std::time::{Duration, Instant};

    let mut di = DirectInput::new().unwrap();
    let infos: Vec<_> = di
        .devices()
        .unwrap()
        .into_iter()
        .filter(|d| !d.is_vjoy())
        .collect();
    let mut devices: Vec<_> = infos.iter().map(|i| di.open(i).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(200));
    let mut last: Vec<_> = devices.iter_mut().map(|d| d.poll().unwrap()).collect();
    let mut changed = vec![0u32; devices.len()];
    let (mut wakes, mut timeouts) = (0u32, 0u32);
    println!("Measuring for 10 s: move the throttle and the rudder now.");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if wait_any(devices.iter(), None, Duration::from_millis(20)) == Woke::Device {
            wakes += 1;
        } else {
            timeouts += 1;
        }
        for (i, d) in devices.iter_mut().enumerate() {
            let now = d.poll().unwrap();
            if now != last[i] {
                changed[i] += 1;
                last[i] = now;
            }
        }
    }
    println!(
        "{} wakes from device data, {} timeouts (20 ms with no data at all)",
        wakes, timeouts
    );
    for (info, n) in infos.iter().zip(&changed) {
        println!("{:<26} changed {:>5} times ({:>4}/s)", info.name, n, n / 10);
    }
}

#[cfg(not(windows))]
fn main() {}
