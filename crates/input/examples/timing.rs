//! How long each backend operation takes on this PC (`cargo run -p sidestick-input --example timing`).

#[cfg(windows)]
fn main() {
    use sidestick_input::directinput::DirectInput;
    use sidestick_input::{InputBackend, InputDevice};
    use std::time::Instant;

    let t = Instant::now();
    let mut di = DirectInput::new().unwrap();
    println!(
        "DirectInput::new      {:>8.2} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    for _ in 0..2 {
        let t = Instant::now();
        let ids = di.instance_ids().unwrap();
        println!(
            "instance_ids ({})      {:>8.2} ms",
            ids.len(),
            t.elapsed().as_secs_f64() * 1e3
        );
    }
    let t = Instant::now();
    let infos = di.devices().unwrap();
    println!(
        "devices() ({})         {:>8.2} ms",
        infos.len(),
        t.elapsed().as_secs_f64() * 1e3
    );
    for info in infos.iter().filter(|d| !d.is_vjoy()) {
        let t = Instant::now();
        let mut d = di.open(info).unwrap();
        let open = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let changed = di.layout_changed(&d);
        let layout = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        for _ in 0..1000 {
            let _ = d.poll();
        }
        let poll = t.elapsed().as_secs_f64() * 1e3 / 1000.0;
        println!(
            "{:<26} open {open:>7.2} ms, layout_changed {layout:>6.2} ms ({changed}), poll {poll:.4} ms",
            info.name
        );
    }
    // Opening a device that isn't there (what retrying a lost device does while it's gone).
    if let Some(mut gone) = infos.iter().find(|d| !d.is_vjoy()).cloned() {
        gone.instance = "{00000000-1111-2222-3333-444455556666}".into();
        for _ in 0..3 {
            let t = Instant::now();
            let r = di.open(&gone).is_ok();
            println!(
                "open (device gone)     {:>8.2} ms ({r})",
                t.elapsed().as_secs_f64() * 1e3
            );
        }
    }
    let t = Instant::now();
    let present = sidestick_input::hidhide::present_game_controllers();
    println!(
        "present_game_controllers ({}) {:>6.2} ms",
        present.len(),
        t.elapsed().as_secs_f64() * 1e3
    );
    let t = Instant::now();
    let s = sidestick_input::hidhide::status();
    println!(
        "hidhide::status ({s:?}) {:>8.2} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
}

#[cfg(not(windows))]
fn main() {}
