//! `sidestick-probe`: one game controller's raw readings, step by step, to a text file a tester sends us (DESIGN.md
//! "Device health", the probe). A small exe of its own, sent without a tester build:
//! double-clicked, it lists the game controllers, the tester picks one, then the console walks through the steps,
//! Enter to go on. Read only: nothing on the PC or the device is changed. Its first job: the VelocityOne Flight's
//! endless trim wheel (EDGE_CASES H24): its range, counts per turn, how it wraps.
//!
//! The readings are the device's own HID input reports, as `sidestick record` takes them (every axis's raw value and
//! its value on -1 .. 1, with each axis's HID usage and logical range in the head), so a counter's wrap shows in its
//! raw counts.

#[cfg_attr(not(windows), allow(dead_code))] // used on Windows; tested everywhere
mod steps;
#[cfg(windows)]
mod windows;

fn main() {
    #[cfg(windows)]
    std::process::exit(windows::main());
    #[cfg(not(windows))]
    {
        eprintln!("sidestick-probe runs on Windows only.");
        std::process::exit(2);
    }
}
