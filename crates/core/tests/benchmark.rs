//! The evaluation benchmark: how long one update takes on big profiles, against the budget: **under 0.5 ms** for one
//! update of a big profile.
//!
//! - "real-sized": a real Star Citizen profile in Joystick Gremlin Ex: 4 devices, ~160 stacks, 8 modes
//!   two levels deep, a few curves, keys, mode switches and conditions, and LEDs (a real throttle has 20).
//! - "crazy user": ~10× that, plus hundreds of conditions, zones, repeating macros and LEDs.
//!
//! Each is measured with one input changing per update (the usual case) and with every input changing at once
//! (the worst case). Timings are only meaningful in a release build, so the tests are ignored by default:
//!
//! ```text
//! cargo test --release -p sidestick-core --test benchmark -- --ignored --nocapture --test-threads=1
//! ```
//!
//! CI runs them like that, one at a time: side by side, each slows the others' timings. Its machines are shared and
//! several times slower than a gaming PC, so each profile has a limit of its own, well above its time there: they catch
//! a blow-up, not a few percent.

use std::borrow::Cow;
use std::fmt::Write;
use std::time::{Duration, Instant};

use std::collections::HashMap;

use sidestick_core::calibration::{
    AxisCalibration, AxisKind, AxisSetupState, Calibrator, DeviceCalibration,
};
use sidestick_core::config::parse_profile;
use sidestick_core::eval::{Evaluator, InputState, StepGate};
use sidestick_core::health::SpikeWatch;
use sidestick_core::input::{Axis, Control, DeviceId, HatValue, InputRef, InputValue};
use sidestick_core::profile::Profile;

/// The budget for one update, evaluation only.
const BUDGET: Duration = Duration::from_micros(500);
/// CI fails above this many times the budget: the real-sized profile (0.16 ms on GitHub's Linux machine, every input
/// changing at once).
const REAL_LIMIT: u32 = 2;
/// The same for the crazy user's (2.3 ms there).
const CRAZY_LIMIT: u32 = 10;
/// Updates per measurement.
const UPDATES: u32 = 2_000;
/// How many updates (1 ms each) a game state value holds in the timings: past the game state's wait (M17), so configs
/// change and their cost is measured.
const GAME_HOLD: u32 = 300;

const AXES: [&str; 8] = ["x", "y", "z", "rx", "ry", "rz", "slider0", "slider1"];

#[derive(Debug, Clone, Copy)]
struct Size {
    devices: usize,
    axes_per_device: usize,
    buttons_per_device: usize,
    /// Modes besides Default: the first third under Default, the rest under them.
    modes: usize,
    /// Stacks given to a mode (overriding a button there).
    mode_stacks: usize,
    curves: usize,
    keys: usize,
    switches: usize,
    conditions: usize,
    zones: usize,
    repeating_macros: usize,
    /// LED actions, as a second action on button stacks (with an `off` color).
    leds: usize,
    /// LEDs each mode paints (step 3).
    leds_per_mode: usize,
    /// Axes with a second, precision curve linked to one shared condition (DESIGN.md "A preset's condition, shared in a
    /// profile").
    shared_axes: usize,
    /// Every update runs these too: merges (toe brakes), smoothed axes, split axes, and button
    /// actions with a pulse, a long press or a toggle.
    merges: usize,
    smoothed: usize,
    splits: usize,
    pulses: usize,
    presses: usize,
    toggles: usize,
    /// Cycles (DESIGN.md "The cycle"): a button stepping through three rows, a counter moved on a release; every other
    /// one synced to the game (step 5), its tags looked at each step.
    cycles: usize,
    /// A game device (the game telemetry, M15): its values with bounds, each with a zone lighting an LED; its
    /// states, four values each, each a stack lighting one (a game input sends nothing); and stacks reading its first
    /// state as a condition.
    game_values: usize,
    game_states: usize,
    game_conditions: usize,
    /// Its numbers in a unit (airspeed), each with a zone above a speed (its margin from the list) and a band.
    game_numbers: usize,
    /// The game state layer (IDEAS.md): configs used for the game's states' values, picked at every step, each with a
    /// stack of its own on the first device.
    game_configs: usize,
    /// Game commands (output to the game): button actions sending one to the add-on, an event on their edges.
    game_commands: usize,
    /// Game axes (output to the game, its axes): a second action on an axis stack, to the game with a curve, a level on
    /// every update.
    game_axes: usize,
    /// Axes moved by steps (DESIGN.md "Encoder to axis"): two buttons each past the device's others, every other one's
    /// clicks counted by its device.
    stepped: usize,
    /// Axes with a saturation (DESIGN.md "Saturation"), all moved by the first stepped axis: one knob for several.
    saturated: usize,
    /// Axes with a trim (DESIGN.md "Trim"), each by a stepped axis of its own: one axis per knob.
    trimmed: usize,
    /// Texts on screens (DESIGN.md "The Screen action"), every other one with a second text and both with a light, on 12 keys and 6 strips' parts; beside them each
    /// stepped axis's value and each game number's.
    screens: usize,
}

const REAL: Size = Size {
    devices: 4,
    axes_per_device: 6,
    buttons_per_device: 34,
    modes: 7,
    mode_stacks: 20,
    curves: 4,
    keys: 9,
    switches: 7,
    conditions: 4,
    zones: 0,
    repeating_macros: 0,
    leds: 20,
    leds_per_mode: 10,
    shared_axes: 6,
    merges: 1,
    smoothed: 2,
    splits: 1,
    pulses: 6,
    presses: 4,
    toggles: 3,
    cycles: 2,
    game_values: 3,
    game_states: 2,
    game_conditions: 2,
    game_numbers: 2,
    game_configs: 3,
    game_commands: 6,
    game_axes: 4,
    stepped: 2,
    saturated: 3,
    trimmed: 2,
    screens: 14,
};

const CRAZY: Size = Size {
    devices: 10,
    axes_per_device: 8,
    buttons_per_device: 120,
    modes: 40,
    mode_stacks: 400,
    curves: 40,
    keys: 90,
    switches: 70,
    conditions: 300,
    zones: 50,
    repeating_macros: 5,
    leds: 200,
    leds_per_mode: 20,
    shared_axes: 40,
    merges: 10,
    smoothed: 40,
    splits: 10,
    pulses: 60,
    presses: 60,
    toggles: 40,
    cycles: 20,
    game_values: 20,
    game_states: 10,
    game_conditions: 20,
    game_numbers: 10,
    game_configs: 10,
    game_commands: 60,
    game_axes: 40,
    stepped: 10,
    saturated: 40,
    trimmed: 10,
    screens: 60,
};

/// The game device's add-on (the fake one's signature).
const GAME: &str = "fake";

/// A state's values, as the gear's.
const STATE_VALUES: [&str; 4] = ["deployed", "deploying", "retracted", "retracting"];

fn device(d: usize) -> String {
    format!("0b1c2d3e-0000-4000-8000-{:012}", d + 1)
}

fn from_button(d: usize, b: usize) -> String {
    format!("{{ device = \"{}\", button = {} }}", device(d), b + 1)
}

/// A profile of that size, as a profile file: every device to its own vJoy device.
fn profile_text(size: Size) -> String {
    let mut t = String::from("format = 1\n\n[profile]\nname = \"Benchmark\"\n\n");
    for m in 0..size.modes {
        let parent = if m < size.modes.div_ceil(3) {
            String::new()
        } else {
            format!("parent = \"m{}\"\n", m % size.modes.div_ceil(3) + 1)
        };
        // Hidden IDs (DESIGN.md "Identity and names"): the modes m1 …, the zones after them.
        writeln!(
            t,
            "[[mode]]\nid = \"m{}\"\nname = \"M{m}\"\n{parent}",
            m + 1
        )
        .unwrap();
        // Its LED colors, on the first device's on-board and slave boards.
        if size.leds_per_mode > 0 {
            t.push_str("leds = [\n");
            // And a group, as the canvas makes them (DESIGN.md "The LED canvas", point 5).
            if size.leds > 0 {
                writeln!(
                    t,
                    "  {{ device = \"{}\", group = \"g90000\", color = \"blue\" }},",
                    device(0)
                )
                .unwrap();
            }
            for n in 0..size.leds_per_mode {
                let board = if n < 20 { "onboard" } else { "slave" };
                writeln!(
                    t,
                    "  {{ device = \"{}\", led = \"{board}:{}\", color = \"purple\" }},",
                    device(0),
                    n % 20 + 1
                )
                .unwrap();
            }
            t.push_str("]\n");
        }
    }
    // The game state configs, numbered from 95000, apart from every other ID (one number, one thing): each used for
    // a row of two state values (all must be on) first, then one value alone, a stack each.
    for c in 0..size.game_configs.min(size.game_states * STATE_VALUES.len()) {
        let (state, value) = (c / STATE_VALUES.len(), STATE_VALUES[c % STATE_VALUES.len()]);
        let two = (size.game_states > 1).then(|| {
            format!(
                "{{ game = \"{GAME}\", is = {{ s{state} = \"{value}\", s{} = \"{value}\" }} }}, ",
                (state + 1) % size.game_states
            )
        });
        writeln!(
            t,
            "[[game_state]]\nid = \"m{}\"\nname = \"G{c}\"\n\
             used_for = [{}{{ game = \"{GAME}\", state = \"s{state}\", is = \"{value}\" }}]\n",
            95_000 + c,
            two.unwrap_or_default(),
        )
        .unwrap();
        writeln!(
            t,
            "[[stack]]\nfrom = {}\nmode = \"m{}\"\n\n[[stack.action]]\nto = {{ vjoy = 1, button = {} }}\n",
            from_button(0, c % size.buttons_per_device.max(1)),
            95_000 + c,
            c % 128 + 1
        )
        .unwrap();
    }
    // An LED sequence, shown by a quarter of the LED actions (step 4).
    if size.leds > 0 {
        // A group of ten LEDs per device, set by a fifth of the LED actions and by every mode.
        for d in 0..size.devices {
            writeln!(
                t,
                "[[led_group]]
id = \"g{}\"
name = \"Group {d}\"
device = \"{}\"
leds = [{}]
",
                90000 + d,
                device(d),
                (1..=10)
                    .map(|n| format!("\"onboard:{n}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .unwrap();
        }
        t.push_str("[[led_sequence]]\nname = \"Gear\"\nsteps = [{ color = \"red\", blink_ms = 300, ms = 4000 }, { color = \"green\" }]\n\n");
    }
    // One shared condition (the precision curve's), any of two buttons of the first device, lit (DESIGN.md "A
    // condition's light": one LED pick per linked action, every update).
    if size.shared_axes > 0 {
        writeln!(
            t,
            "[[shared_condition]]
id = \"c9999\"
preset = \"Precision\"
when_any = [{}, {}]
light = [{{ targets = [{{ device = \"{}\", led = \"onboard:1\" }}], color = \"green\", blink = \"slow\" }}]
",
            from_button(0, size.buttons_per_device.saturating_sub(2)),
            from_button(0, size.buttons_per_device.saturating_sub(1)),
            device(0)
        )
        .unwrap();
    }
    for m in 0..size.repeating_macros {
        writeln!(
            t,
            "[[macro]]\nname = \"Repeat{m}\"\nsteps = [{{ key = \"F{}\" }}, {{ wait = {{ ms = 200, until = {{ game = \"{GAME}\", state = \"s0\", is = \"{}\" }} }} }}, {{ game = \"{GAME}\", command = \"c0\" }}, {{ game = \"{GAME}\", command = \"c1\" }}]\n",
            m + 1,
            // A wait on the game (IDEAS.md "The waits on the game"): looked at on each step a run stands there.
            STATE_VALUES[(m + 1) % STATE_VALUES.len()]
        )
        .unwrap();
    }
    let mut game_commands = 0;
    let mut game_axes = 0;
    let (mut curves, mut keys, mut switches, mut conditions, mut zones, mut repeats, mut leds) =
        (0, 0, 0, 0, 0, 0, 0);
    let mut shared = 0;
    let (mut smoothed, mut splits, mut pulses, mut presses, mut toggles) = (0, 0, 0, 0, 0);
    let mut saturated = 0;
    let mut trimmed = 0;
    let mut cycles = 0;
    let mut game_conditions = 0;
    // Merges: the device's first two axes as toe brakes, on a vJoy axis of their own.
    for m in 0..size.merges.min(size.devices) {
        writeln!(
            t,
            "[[merge]]\nid = \"mg{0}\"\nname = \"Brakes {m}\"\n\
             from = [{{ device = \"{1}\", axis = \"x\" }}, {{ device = \"{1}\", axis = \"y\" }}]\n\
             how = \"max\"\nrange = \"one-sided\"\n\n\
             [[stack]]\nfrom = {{ merge = \"mg{0}\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = {2}, axis = \"slider1\" }}\n",
            80000 + m,
            device(m),
            m % 16 + 1
        )
        .unwrap();
    }
    for s in 0..size.stepped {
        let d = s % size.devices;
        writeln!(
            t,
            "[[stepped_axis]]\nid = \"sa{0}\"\nname = \"Trim {s}\"\nup = {1}\ndown = {2}\nclicks = 100\n\n\
             [[stack]]\nfrom = {{ stepped_axis = \"sa{0}\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = {3}, axis = \"slider1\" }}\n\n\
             [[stack.action]]\nscreen = {{ on = {4}, value = \"output\", name = \"Trim\" }}\n",
            85000 + s,
            from_button(d, 200 + 2 * s),
            from_button(d, 201 + 2 * s),
            16 - s % 16,
            from_button(0, 8 + s % 12)
        )
        .unwrap();
    }
    for d in 0..size.devices {
        let vjoy = d % 16 + 1;
        for (a, axis) in AXES.iter().take(size.axes_per_device).enumerate() {
            // An axis with a zone gets a master arm on its stack, so the zone is gated too (Z9).
            let gate = if zones < size.zones && a == 0 {
                format!(
                    "when = [{}]\n",
                    from_button(
                        (d + 1) % size.devices,
                        size.buttons_per_device.saturating_sub(1)
                    )
                )
            } else {
                String::new()
            };
            writeln!(
                t,
                "[[stack]]\nfrom = {{ device = \"{}\", axis = \"{axis}\" }}\n{gate}\n[[stack.action]]\nto = {{ vjoy = {vjoy}, axis = \"{axis}\" }}",
                device(d)
            )
            .unwrap();
            if curves < size.curves {
                curves += 1;
                t.push_str("deadzone = { center = 0.03 }\ncurve = { expo = 0.3 }\n");
            }
            if smoothed < size.smoothed {
                smoothed += 1;
                t.push_str("smoothing = true\n");
            }
            if game_axes < size.game_axes {
                game_axes += 1;
                writeln!(
                    t,
                    "\n[[stack.action]]\nto = {{ game = \"{GAME}\", game_axis = \"a{game_axes}\" }}\ncurve = {{ expo = 0.2 }}"
                )
                .unwrap();
            }
            if saturated < size.saturated && size.stepped > 0 {
                saturated += 1;
                writeln!(
                    t,
                    "\n[[stack.action]]\nsaturation = {{ vjoy = {vjoy}, axis = \"{axis}\" }}\nmax = 30\nby = {{ stepped_axis = \"sa85000\" }}\nscreen = {{ on = {}, name = \"Strength\" }}",
                    from_button(0, 24)
                )
                .unwrap();
            }
            if trimmed < size.trimmed.min(size.stepped) {
                writeln!(
                    t,
                    "\n[[stack.action]]\ntrim = {{ vjoy = {vjoy}, axis = \"{axis}\" }}\nmax = 30\nby = {{ stepped_axis = \"sa{}\" }}\nscreen = {{ on = {}, name = \"Trim\" }}",
                    85000 + trimmed,
                    from_button(0, 25 + trimmed)
                )
                .unwrap();
                trimmed += 1;
            }
            // A split (T1): the second axis's two halves on two vJoy axes.
            if splits < size.splits && a == 1 {
                splits += 1;
                writeln!(
                    t,
                    "\n[[stack.action]]\nto = {{ vjoy = {vjoy}, axis = \"rx\" }}\npart = [0, 50]\n\n\
                     [[stack.action]]\nto = {{ vjoy = {vjoy}, axis = \"ry\" }}\npart = [50, 100]"
                )
                .unwrap();
            }
            if shared < size.shared_axes {
                shared += 1;
                writeln!(
                    t,
                    "
[[stack.action]]
to = {{ vjoy = {vjoy}, axis = \"{axis}\" }}
preset = \"Precision\"
shared_condition = \"c9999\""
                )
                .unwrap();
            }
            if zones < size.zones && a == 0 {
                zones += 1;
                writeln!(
                    t,
                    "\n[[stack.action]]\nzone = {{ id = \"z{}\", name = \"Z{zones}\", in = [80, 100] }}",
                    size.modes + zones
                )
                .unwrap();
            }
            t.push('\n');
        }
        for b in 0..size.buttons_per_device {
            write!(t, "[[stack]]\nfrom = {}\n", from_button(d, b)).unwrap();
            // A condition on another device's button, as a whole stack's.
            if conditions < size.conditions && b % 3 == 0 {
                conditions += 1;
                writeln!(t, "when = [{}]", from_button((d + 1) % size.devices, b)).unwrap();
            } else if game_conditions < size.game_conditions && size.game_states > 0 && b % 3 == 1 {
                // While the game's first state reads its first value (the gear deployed).
                game_conditions += 1;
                writeln!(
                    t,
                    "when = [{{ game = \"{GAME}\", state = \"s0\", is = \"{}\" }}]",
                    STATE_VALUES[0]
                )
                .unwrap();
            }
            t.push_str("\n[[stack.action]]\n");
            if switches < size.switches && size.modes > 0 && b % 5 == 4 {
                switches += 1;
                writeln!(
                    t,
                    "switch = {{ toggle = \"m{}\" }}\n",
                    switches % size.modes + 1
                )
                .unwrap();
            } else if game_commands < size.game_commands && b % 6 == 2 {
                game_commands += 1;
                // Value commands: one "Set to", one "Hold at" and one "Step" (it repeats while held) in six.
                let does = match game_commands % 6 {
                    1 => "name = \"SET_0\", set = 33".to_string(),
                    2 => "name = \"HOLD_0\", hold = 60".to_string(),
                    3 => "name = \"STEP_0\", step = -5, wrap = true".to_string(),
                    _ => format!("command = \"c{}\"", game_commands % 20),
                };
                writeln!(t, "to = {{ game = \"{GAME}\", {does} }}\n").unwrap();
            } else if keys < size.keys && b % 4 == 3 {
                keys += 1;
                writeln!(t, "to = {{ key = \"F{}\" }}\n", keys % 12 + 1).unwrap();
            } else if repeats < size.repeating_macros && b % 7 == 6 {
                writeln!(
                    t,
                    "to = {{ macro = \"Repeat{repeats}\" }}\nrepeat_ms = 500\n"
                )
                .unwrap();
                repeats += 1;
            } else if cycles < size.cycles && b % 7 == 5 {
                cycles += 1;
                // Every other one synced to the game (step 5): its rows tagged, looked at each step.
                let tag = |is: &str| {
                    if cycles % 2 == 0 {
                        format!(
                            ", sets = {{ game = \"{GAME}\", state = \"c{cycles}\", is = \"{is}\" }}"
                        )
                    } else {
                        String::new()
                    }
                };
                writeln!(
                    t,
                    "rows = [{{ steps = [{{ vjoy = {vjoy}, button = 121 }}]{} }}, {{ steps = [{{ vjoy = {vjoy}, button = 122 }}]{} }}, {{ steps = [{{ set_axis = {{ stepped_axis = \"sa85000\", to = 21 }} }}]{} }}]\n",
                    tag("up"),
                    tag("off"),
                    tag("down")
                )
                .unwrap();
            } else {
                writeln!(t, "to = {{ vjoy = {vjoy}, button = {} }}", b % 128 + 1).unwrap();
                if pulses < size.pulses && b % 6 == 1 {
                    pulses += 1;
                    t.push_str("pulse = \"press\"\n");
                } else if presses < size.presses && b % 6 == 2 {
                    presses += 1;
                    t.push_str("press = \"long\"\n");
                } else if toggles < size.toggles && b % 6 == 5 {
                    toggles += 1;
                    t.push_str("toggle = true\n");
                }
                t.push('\n');
                // An LED too, on the same device: on-board LEDs 1-20, then the slave board's.
                if leds < size.leds && b % 2 == 1 {
                    let (board, n) = if leds % 40 < 20 {
                        ("onboard", leds % 20 + 1)
                    } else {
                        ("slave", leds % 20 + 1)
                    };
                    // A fifth of them on the device's group.
                    let target = if leds % 5 == 2 {
                        format!("device = \"{}\", group = \"g{}\"", device(d), 90000 + d)
                    } else if leds % 5 == 4 {
                        // Another fifth on a list: this LED, the device's group and an LED of the
                        // next device.
                        format!(
                            "targets = [{{ device = \"{0}\", led = \"{board}:{n}\" }}, {{ device = \"{0}\", \
                             group = \"g{1}\" }}, {{ device = \"{2}\", led = \"onboard:{n}\" }}]",
                            device(d),
                            90000 + d,
                            device((d + 1) % size.devices)
                        )
                    } else {
                        format!("device = \"{}\", led = \"{board}:{n}\"", device(d))
                    };
                    if leds % 10 == 7 {
                        // Every tenth as lines (the GUI's form): its LED and its device's group
                        // blinking, a wait, the next device's LED green.
                        writeln!(
                            t,
                            "[[stack.action]]\nleds = [\n  {{ targets = [{{ device = \"{0}\", led = \"{board}:{n}\" }}, \
                             {{ device = \"{0}\", group = \"g{1}\" }}], color = \"red\", blink = \"fast\" }},\n  \
                             {{ wait_ms = 4000 }},\n  {{ targets = [{{ device = \"{2}\", led = \"onboard:{n}\" }}], \
                             color = \"green\" }},\n]\n",
                            device(d),
                            90000 + d,
                            device((d + 1) % size.devices)
                        )
                        .unwrap();
                    } else {
                        writeln!(
                            t,
                            "[[stack.action]]\nto = {{ {target}, {}, off = \"green\" }}\n",
                            if leds % 4 == 0 {
                                "sequence = \"Gear\""
                            } else {
                                "color = \"red\""
                            }
                        )
                        .unwrap();
                    }
                    leds += 1;
                }
            }
        }
    }
    for z in 1..=zones {
        writeln!(t, "[[stack]]\nfrom = {{ zone = \"z{}\" }}\n\n[[stack.action]]\nto = {{ vjoy = 16, button = {z} }}\n", size.modes + z).unwrap();
    }
    // The game device: a zone on each value, a stack per state value. A game input sends nothing: each lights an
    // LED on the first device.
    for v in 0..size.game_values {
        writeln!(
            t,
            "[[stack]]\nfrom = {{ game = \"{GAME}\", value = \"v{v}\" }}\n\n[[stack.action]]\n\
             zone = {{ id = \"z{0}\", name = \"Game {v}\", in = [0, 25], range = \"one-sided\" }}\n\n\
             [[stack]]\nfrom = {{ zone = \"z{0}\" }}\n\n[[stack.action]]\nto = {{ device = \"{1}\", led = \"slave:{2}\", color = \"blue\" }}\n",
            70000 + v,
            device(0),
            v % 20 + 1
        )
        .unwrap();
    }
    for n in 0..size.game_numbers {
        writeln!(
            t,
            "[[stack]]\nfrom = {{ game = \"{GAME}\", number = \"n{n}\" }}\n\n[[stack.action]]\n\
             zone = {{ id = \"z{0}\", name = \"Fast {n}\", at_least = 250, unit = \"knots\" }}\n\n\
             [[stack.action]]\nzone = {{ id = \"z{1}\", name = \"Band {n}\", at_least = 100, at_most = 140, unit = \"knots\", margin = 2 }}\n\n\
             [[stack.action]]\nscreen = {{ on = {4}, value = \"output\", name = \"Speed\", decimals = 1, look = \"dial\" }}\n\n\
             [[stack]]\nfrom = {{ zone = \"z{0}\" }}\n\n[[stack.action]]\nto = {{ device = \"{2}\", led = \"slave:{3}\", color = \"red\" }}\n\n\
             [[stack]]\nfrom = {{ zone = \"z{1}\" }}\n\n[[stack.action]]\nto = {{ device = \"{2}\", led = \"slave:{3}\", color = \"green\" }}\n",
            75000 + 2 * n,
            75001 + 2 * n,
            device(0),
            n % 20 + 1,
            from_button(0, 12 + n % 12)
        )
        .unwrap();
    }
    for s in 0..size.game_states {
        for (k, value) in STATE_VALUES.iter().enumerate() {
            writeln!(
                t,
                "[[stack]]\nfrom = {{ game = \"{GAME}\", state = \"s{s}\", is = \"{value}\" }}\n",
            )
            .unwrap();
            // Each state value lit on the first device (the game's truth on the LEDs, IDEAS.md point 6).
            writeln!(
                t,
                "[[stack.action]]\nto = {{ device = \"{}\", led = \"slave:{}\", color = \"green\", off = \"red\" }}\n",
                device(0),
                (s * 4 + k) % 20 + 1
            )
            .unwrap();
        }
    }
    // Stacks given to modes: a button sends another vJoy button there.
    for s in 0..size.mode_stacks.min(size.devices * size.buttons_per_device) {
        let (d, b) = (s % size.devices, s / size.devices);
        writeln!(
            t,
            "[[stack]]\nfrom = {}\nmode = \"m{}\"\n\n[[stack.action]]\nto = {{ vjoy = {}, button = {} }}\n",
            from_button(d, b),
            s % size.modes.max(1) + 1,
            d % 16 + 1,
            (b + 64) % 128 + 1
        )
        .unwrap();
    }
    // Its background, its data and its ring.
    let light = "targets = [{ this_key = true }, { this_key = \"data\" }, { this_key = \"ring\" }]";
    for n in 0..size.screens {
        let (d, b) = (n % size.devices, n / size.devices);
        writeln!(
            t,
            "[[stack]]\nfrom = {}\n\n[[stack.action]]\nscreen = {{ on = {}, text = \"Text {n}\", {} }}\n",
            from_button(d, b),
            match n % 18 {
                key @ 0..12 => from_button(0, 8 + key),
                part => format!(
                    "{{ device = \"{}\", strip = \"{}\", part = \"{}\" }}",
                    device(0),
                    ["left", "right"][part % 2],
                    ["top", "middle", "bottom"][(part - 12) / 2]
                ),
            },
            match (n % 18 < 12, n % 2 == 0) {
                (true, true) => format!("leds = [{{ {light}, color = \"blue\" }}], again = {{ text = \"On\", leds = [{{ {light}, color = \"red\", blink = \"fast\" }}] }}"),
                (true, false) => format!("leds = [{{ {light}, color = \"blue\" }}]"),
                (false, _) => "background = \"blue\"".to_string(),
            }
        )
        .unwrap();
    }
    // Each axis moved by steps set from two buttons of its own (DESIGN.md "Set an axis"), a press and a long one.
    for s in 0..size.stepped {
        for (n, (to, press)) in [("-15.5", ""), ("0", "press = \"long\"\n")]
            .iter()
            .enumerate()
        {
            writeln!(
                t,
                "[[stack]]\nfrom = {}\n\n[[stack.action]]\nset_axis = {{ stepped_axis = \"sa{}\", to = {to} }}\n{press}",
                from_button(s % size.devices, 240 + 2 * s + n),
                85000 + s
            )
            .unwrap();
        }
    }
    // The brightness (DESIGN.md "Brightness"), up and down on two buttons of the first device.
    for (n, turn) in ["up", "down"].iter().enumerate() {
        writeln!(
            t,
            "[[stack]]\nfrom = {}\n\n[[stack.action]]\nbrightness = \"{turn}\"\n",
            from_button(0, size.buttons_per_device + n)
        )
        .unwrap();
    }
    t
}

/// The stepped axes' buttons, every other axis's with the clicks its device counts.
fn stepped_inputs(profile: &Profile) -> impl Iterator<Item = (InputRef, InputValue)> + '_ {
    let counted = |i: InputRef| match i.control {
        Control::Button(n) => InputRef {
            control: Control::Clicks(n),
            ..i
        },
        _ => i,
    };
    const NONE_YET: InputValue = InputValue::Clicks {
        total: 0,
        played: 0,
    };
    (profile.stepped.iter().enumerate()).flat_map(move |(n, a)| {
        a.buttons().flat_map(move |b| {
            let count = (n % 2 == 1).then(|| (counted(b), NONE_YET));
            [(b, InputValue::Button(false))].into_iter().chain(count)
        })
    })
}

/// Every input the profile reads, at rest.
fn inputs_at_rest(profile: &Profile) -> InputState {
    profile
        .stacks
        .iter()
        .filter(|s| !s.input.device.is_virtual())
        .map(|s| {
            let value = match s.input.control {
                Control::Axis(_) | Control::Value(_) => InputValue::Axis(0.0),
                Control::Button(_) => InputValue::Button(false),
                Control::Hat(_) => InputValue::Hat(Default::default()),
                Control::Number(_) => InputValue::Number(0.0),
                Control::Clicks(_) => unreachable!("no stack is on a count"),
            };
            (s.input, value)
        })
        .chain(stepped_inputs(profile))
        // The game's heartbeat, as its add-on feeds it while it talks: a wait on the game stays frozen, looked at each step.
        .chain(
            (profile.stacks.iter())
                .map(|s| s.input.device)
                .filter(|d| d.is_game())
                .map(|device| {
                    let alive = InputRef {
                        device,
                        control: sidestick_core::game::ALIVE,
                    };
                    (alive, InputValue::Axis(0.0))
                }),
        )
        .collect()
}

/// Moves an input a little, as a sensor or a hand would. A game's state value holds [`GAME_HOLD`] updates: shorter
/// than the game state's wait (EDGE_CASES M17), no config would ever change and its cost would go unmeasured.
fn wiggle(input: InputRef, value: &mut InputValue, step: u32) {
    let step = match (input.device.is_game(), &value) {
        (true, InputValue::Button(_)) => step / GAME_HOLD,
        _ => step,
    };
    match value {
        InputValue::Axis(v) => *v = f64::from(step % 200) / 100.0 - 1.0,
        InputValue::Button(b) => *b = step.is_multiple_of(2),
        InputValue::Number(n) => *n = f64::from(step % 400),
        InputValue::Hat(_) => {}
        InputValue::Clicks { total, played } => {
            *total += 1;
            *played = *total;
        }
    }
}

#[derive(Debug)]
struct Timing {
    average: Duration,
    worst: Duration,
    /// Updates whose step the step skip skipped (no input changed after calibration).
    skipped: u32,
    /// The game state configs taken.
    configs: u32,
}

/// Every device calibrated, every axis (DESIGN.md "The doctor" point 9, step 4): an off-center band and the noise
/// filter, the most an axis's calibration does on an update; every other axis a throttle with a detent,
/// its zone's value worked out on each update.
fn calibrators(state: &InputState) -> HashMap<DeviceId, Calibrator> {
    let cal = AxisCalibration::new(AxisKind::Centered, (-0.98, 0.97), (-0.03, 0.02), 0.01).unwrap();
    let detent = AxisCalibration::new(AxisKind::Free, (-0.98, 0.97), (0.3, 0.34), 0.01).unwrap();
    let device: DeviceCalibration = Axis::ALL
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let c = if i % 2 == 0 { cal } else { detent };
            (a, AxisSetupState::Calibrated(c))
        })
        .collect();
    state
        .keys()
        .map(|k| (k.device, Calibrator::new(&device)))
        .collect()
}

/// `all`: every input changes at each update; otherwise one, in turn. `held`: Hold inputs is on (DESIGN.md "Hold
/// inputs"): the axes copied to their held values, inside the measured time. Every reading goes through its device's calibration
/// first, inside the measured time too.
fn measure(profile: &Profile, all: bool, held: bool) -> Timing {
    let mut state = inputs_at_rest(profile);
    let keys: Vec<_> = state.keys().copied().collect();
    let mut evaluator = Evaluator::default();
    let mut now = Duration::ZERO;
    // Warm up: modes, conditions and macros reach their steady state.
    for _ in 0..100 {
        now += Duration::from_millis(1);
        evaluator.step(profile, &state, now);
    }
    let mut calibrators = calibrators(&state);
    // Live health's spike watch (DESIGN.md "Live health, its first case"), every axis filtered: the most it does.
    let mut watches: HashMap<DeviceId, (SpikeWatch, Vec<(Axis, f64)>)> = state
        .keys()
        .map(|k| {
            let watch = SpikeWatch::new(Axis::ALL.map(|a| (a, true)), Duration::from_millis(2));
            (k.device, (watch, Vec::with_capacity(8)))
        })
        .collect();
    let mut calibrated = InputState::new();
    let mut hold = sidestick_core::hold::Hold::default();
    if held {
        hold.hold(&state, now);
    }
    let mut gate = StepGate::default();
    let mut skipped = 0;
    let (mut config, mut configs) = (None, 0);
    let (mut total, mut worst) = (Duration::ZERO, Duration::ZERO);
    for step in 0..UPDATES {
        if all {
            for key in &keys {
                wiggle(*key, state.get_mut(key).unwrap(), step);
            }
        } else {
            let key = keys[step as usize % keys.len()];
            wiggle(key, state.get_mut(&key).unwrap(), step);
        }
        now += Duration::from_millis(1);
        let start = Instant::now();
        // As the run loop does: each device's report through its spike watch, then each reading through the watch
        // and its device's calibration on its way in.
        for (_, report) in watches.values_mut() {
            report.clear();
        }
        for (&input, &value) in &state {
            if let (Control::Axis(a), InputValue::Axis(v)) = (input.control, value)
                && let Some((_, report)) = watches.get_mut(&input.device)
            {
                report.push((a, v));
            }
        }
        for (watch, report) in watches.values_mut() {
            watch.at_wake(now, Some(report));
        }
        calibrated.clear();
        for (&input, &value) in &state {
            let value = match (input.control, value) {
                (Control::Axis(a), InputValue::Axis(v)) => match calibrators.get_mut(&input.device)
                {
                    Some(c) => {
                        let v = watches.get(&input.device).map_or(v, |(w, _)| w.pass(a, v));
                        InputValue::Axis(c.apply(a, v))
                    }
                    None => value,
                },
                _ => value,
            };
            calibrated.insert(input, value);
        }
        // Through the step skip, as the run loop: its compare, and a step when an input changed.
        let stepped = match hold.feed(&calibrated, now) {
            Cow::Owned(mut held) => gate.step(&mut evaluator, profile, &mut held, now, true),
            Cow::Borrowed(_) => gate.step(&mut evaluator, profile, &mut calibrated, now, true),
        };
        let took = start.elapsed();
        skipped += u32::from(!stepped);
        std::hint::black_box(gate.parts());
        if evaluator.game_state() != config {
            config = evaluator.game_state();
            configs += 1;
        }
        total += took;
        worst = worst.max(took);
    }
    Timing {
        average: total / UPDATES,
        worst,
        skipped,
        configs,
    }
}

/// An update whose step is skipped (nothing changed, nothing due): the inputs' compare, the step skip's cost.
fn measure_skip(profile: &Profile) -> Timing {
    let state = inputs_at_rest(profile);
    let mut evaluator = Evaluator::default();
    let mut gate = StepGate::default();
    let mut buffer = state.clone();
    let mut now = Duration::ZERO;
    for _ in 0..100 {
        now += Duration::from_millis(1);
        buffer.clone_from(&state);
        gate.step(&mut evaluator, profile, &mut buffer, now, true);
    }
    let (mut total, mut worst, mut skipped) = (Duration::ZERO, Duration::ZERO, 0);
    for _ in 0..UPDATES {
        now += Duration::from_millis(1);
        buffer.clone_from(&state);
        let start = Instant::now();
        let stepped = gate.step(&mut evaluator, profile, &mut buffer, now, true);
        let took = start.elapsed();
        skipped += u32::from(!stepped);
        total += took;
        worst = worst.max(took);
    }
    assert_eq!(skipped, UPDATES, "at rest, every update is skipped");
    Timing {
        average: total / UPDATES,
        worst,
        skipped,
        configs: 0,
    }
}

fn run(name: &str, size: Size, limit: u32) {
    // Seeded as the engine loads it (one numbering): the add-on's whole list numbered, 512 names, in another order than
    // the profile names them; only what the profile reads is fed.
    let profile = sidestick_core::config::parse_profile_seeded(&profile_text(size), &[full_list()])
        .expect("the benchmark profile is valid");
    let actions: usize = profile.stacks.iter().map(|s| s.actions.len()).sum();
    println!(
        "{name}: {} devices, {} stacks, {actions} actions, {} modes",
        size.devices,
        profile.stacks.len(),
        size.modes + 1
    );
    for (what, all, held) in [
        ("one input per update", false, false),
        ("every input per update", true, false),
        ("every input per update, inputs held", true, true),
    ] {
        let t = measure(&profile, all, held);
        println!(
            "  {what}: average {:.1} µs, worst {:.1} µs (budget {} µs), {} of {UPDATES} skipped, {} game state configs taken",
            t.average.as_secs_f64() * 1e6,
            t.worst.as_secs_f64() * 1e6,
            BUDGET.as_micros(),
            t.skipped,
            t.configs
        );
        // The average, not the worst single update: one can be stretched by the OS, not by us.
        assert!(
            t.average < BUDGET * limit,
            "{name}, {what}: {:?} on average, over {limit}× the budget",
            t.average
        );
    }
    let t = measure_skip(&profile);
    println!(
        "  nothing changed (the step skip): average {:.1} µs, worst {:.1} µs",
        t.average.as_secs_f64() * 1e6,
        t.worst.as_secs_f64() * 1e6
    );
}

#[test]
#[ignore = "timings: run in release, see the module doc"]
fn real_sized_profile() {
    run("real-sized", REAL, REAL_LIMIT);
}

#[test]
#[ignore = "timings: run in release, see the module doc"]
fn crazy_user_profile() {
    run("crazy user", CRAZY, CRAZY_LIMIT);
}

/// A small random walk, the same at every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

/// The step skip (DESIGN.md "Device health"): the same inputs and times through an evaluator stepped at
/// every wake and one behind a [`StepGate`] give the same outputs at every wake, over the real-sized profile plus a
/// wheel step, a repeating macro pressing a device button, a long press, a smoothed axis, a mode handover, temporary
/// and hard modes and a hat; with pulses, modes, LED lines with waits, the game away and back, macros stopped, a
/// device through a short dropout and past its grace, the smoothed axis's device through short dropouts; a game
/// device through a dropout, its game closed then started again, then past its grace. Its waits cross every deadline at
/// irregular wakes. Without the run loop's net (a step at least every 20 ms): a hole in the evaluator's own deadlines
/// shows here.
fn skip_changes_nothing(size: Size, seconds: u64, seed: u64) -> (u64, u64, u64) {
    let extra = device(30);
    let text = format!(
        "{}
[[stack]]
from = {{ device = \"{extra}\", button = 1 }}

[[stack.action]]
to = {{ mouse = \"wheel-up\" }}

[[stack]]
from = {{ device = \"{extra}\", button = 2 }}

[[stack.action]]
repeat_ms = 700
steps = [{{ key = \"F5\" }}, {{ device = \"{extra}\", button = 4 }}, {{ wait_ms = 300 }}, {{ vjoy = 1, button = 100 }}]

[[stack]]
from = {{ device = \"{extra}\", button = 4 }}

[[stack.action]]
to = {{ vjoy = 1, button = 102 }}

[[stack]]
from = {{ device = \"{extra}\", button = 7 }}

[[stack.action]]
rows = [{{ steps = [{{ vjoy = 1, button = 103 }}] }}, {{ steps = [{{ key = \"F6\" }}] }}, {{ steps = [{{ vjoy = 1, button = 104 }}] }}]

[[stack]]
from = {{ device = \"{extra}\", button = 8 }}

[[stack.action]]
brightness = \"down\"

[[stepped_axis]]
id = \"sa94000\"
name = \"Held\"
up = {{ device = \"{extra}\", button = 9 }}
down = {{ device = \"{extra}\", button = 10 }}
reset = {{ device = \"{extra}\", button = 11 }}
clicks = 100

[[stack]]
from = {{ stepped_axis = \"sa94000\" }}

[[stack.action]]
to = {{ vjoy = 5, axis = \"rz\" }}

[[stepped_axis]]
id = \"sa94001\"
name = \"Counted\"
up = {{ device = \"{extra}\", button = 12 }}
down = {{ device = \"{extra}\", button = 13 }}
clicks = 40
modes = {{ m3 = false }}

[[stack]]
from = {{ stepped_axis = \"sa94001\" }}

[[stack.action]]
to = {{ vjoy = 5, axis = \"ry\" }}

[[stack]]
from = {{ device = \"{extra}\", button = 12 }}

[[stack.action]]
to = {{ vjoy = 1, button = 105 }}

[[stack]]
from = {{ device = \"{extra}\", button = 3 }}

[[stack.action]]
to = {{ vjoy = 1, button = 101 }}
press = \"long\"

[[stack]]
from = {{ device = \"{extra}\", axis = \"x\" }}

[[stack.action]]
to = {{ vjoy = 5, axis = \"x\" }}
smoothing = true

[[stack]]
from = {{ device = \"{extra}\", axis = \"y\" }}

[[stack.action]]
to = {{ vjoy = 5, axis = \"y\" }}

[[stack]]
from = {{ device = \"{extra}\", axis = \"y\" }}
mode = \"m2\"

[[stack.action]]
to = {{ vjoy = 5, axis = \"y\" }}
invert = true

[[stack]]
from = {{ device = \"{extra}\", button = 5 }}

[[stack.action]]
switch = {{ temporary = \"m3\" }}

[[stack]]
from = {{ device = \"{extra}\", button = 6 }}

[[stack.action]]
switch = {{ hard = \"m4\" }}

[[stack]]
from = {{ device = \"{extra}\", hat = 1 }}

[[stack.action]]
to = {{ vjoy = 5, hat = 1 }}
",
        profile_text(size)
    );
    // The counted one's an odd place: `stepped_inputs` counts its clicks.
    // The add-on's values known, or none of them would play.
    let mut game = sidestick_core::game::GameInputs::new(GAME);
    add_values(&mut game);
    let profile =
        sidestick_core::config::parse_profile_seeded(&text, &[game]).expect("the profile is valid");
    let mut state = inputs_at_rest(&profile);
    let keys: Vec<_> = {
        let mut k: Vec<_> = state.keys().copied().collect();
        k.sort_by_key(|i| format!("{i:?}"));
        k
    };
    let on = |k: &InputRef, d: usize| format!("{:?}", k.device).contains(&device(d));
    // Dropped and back: the second device, briefly, then past its grace (D15).
    let dropping = keys
        .iter()
        .find(|k| on(k, 1))
        .expect("a second device")
        .device;
    // Half the changes on what moves with time: the first device's smoothed axes (its first two), mode switches
    // (buttons 5 and 10: button 5 hands the extra device's y over to its m2 stack) and the precision condition
    // (33 and 34); the extra device's smoothed x, its y, wheel, macro, long press, cycle, brightness, temporary and hard modes,
    // hat, stepped axes (one held, one counted by its device). And the game's values (M15: values moving).
    let game = DeviceId::game(GAME);
    let hot: Vec<_> = (keys.iter())
        .filter(|k| {
            on(k, 30)
                || (matches!(k.control, Control::Value(_) | Control::Number(_))
                    && k.control != sidestick_core::game::ALIVE)
                || (on(k, 0)
                    && matches!(
                        k.control,
                        Control::Axis(Axis::X | Axis::Y) | Control::Button(5 | 10 | 33 | 34)
                    ))
        })
        .copied()
        .collect();
    assert_eq!(
        hot.len(),
        24 + size.game_values + size.game_numbers,
        "the hot inputs: {hot:?}"
    );
    let macro_button = *keys
        .iter()
        .find(|k| on(k, 30) && k.control == Control::Button(2))
        .unwrap();
    let dropped_keys: Vec<_> = keys
        .iter()
        .filter(|k| k.device == dropping)
        .copied()
        .collect();
    let extra_keys: Vec<_> = keys.iter().filter(|k| on(k, 30)).copied().collect();
    let game_keys: Vec<_> = keys.iter().filter(|k| k.device == game).copied().collect();
    assert!(!game_keys.is_empty(), "the game device");
    assert!(
        matches!(game_keys[0].control, Control::Button(_)),
        "a state first (sorted by name)"
    );
    let mut game_open = true;
    let mut plain = Evaluator::default();
    let mut gated = Evaluator::default();
    let mut gate = StepGate::default();
    let mut rng = Lcg(seed);
    let mut now = Duration::ZERO;
    let mut next_input = Duration::ZERO;
    let mut buffer = InputState::new();
    let end = Duration::from_secs(seconds);
    let ms = Duration::from_millis;
    let mut away = false;
    let mut wakes = 0u64;
    // The game state configs taken on a wake with no input changed: the wait's end (M17), through the gate.
    let (mut config, mut on_wait, mut before) = (None, 0u64, InputState::default());
    while now < end {
        now += ms([1, 1, 2, 3, 5, 7, 13, 20][rng.next(8) as usize]);
        wakes += 1;
        // An input changes now and then: mostly quick, at times a long hold (long presses, pulses ending, LED
        // waits, repeats). Values come back to earlier ones, as a hand would.
        if now >= next_input {
            let key = if rng.next(2) == 0 {
                hot[rng.next(hot.len() as u64) as usize]
            } else {
                keys[rng.next(keys.len() as u64) as usize]
            };
            if let Some(v) = state.get_mut(&key) {
                match v {
                    InputValue::Axis(a) => *a = [-1.0, -0.5, 0.0, 0.25, 0.9][rng.next(5) as usize],
                    InputValue::Number(n) => {
                        *n = [0.0, 120.0, 247.0, 250.0, 300.0][rng.next(5) as usize]
                    }
                    InputValue::Button(b) => *b = !*b,
                    // Some clicks, the last one's press going out or still to come.
                    InputValue::Clicks { total, played } => {
                        *total += 1 + rng.next(3) as u32;
                        *played = *total - rng.next(2) as u32;
                    }
                    InputValue::Hat(h) => {
                        *h = [
                            HatValue::Centered,
                            HatValue::Direction(0),
                            HatValue::Direction(9000),
                        ][rng.next(3) as usize];
                    }
                }
            }
            next_input = now + ms([3, 20, 40, 150, 600, 2500][rng.next(6) as usize]);
        }
        // The second device: a short dropout at 5 s, a long one (past the grace) at 12 s. The extra device: a short
        // one every 10 s, back with its axes elsewhere (its smoothed x eases from where it was).
        let secs = now.as_secs_f64();
        let offline = (5.0..5.5).contains(&secs) || (12.0..23.0).contains(&secs);
        let extra_offline = (3.0..3.4).contains(&(secs % 10.0));
        for (keys, offline) in [(&dropped_keys, offline), (&extra_keys, extra_offline)] {
            for k in keys {
                if offline {
                    state.remove(k);
                } else {
                    state.entry(*k).or_insert(match k.control {
                        Control::Axis(_) | Control::Value(_) => InputValue::Axis(0.6),
                        Control::Button(_) => InputValue::Button(false),
                        Control::Hat(_) => InputValue::Hat(HatValue::Centered),
                        Control::Number(_) => InputValue::Number(200.0),
                        // Counted from anywhere: a start.
                        Control::Clicks(_) => InputValue::Clicks {
                            total: 7,
                            played: 7,
                        },
                    });
                }
            }
        }
        // The game telemetry (M15): its heartbeat lost briefly at 2 s, again at 7.6 s, the game closed at 8 s
        // during it (gone at once: only the touched count steps the engine), started again at 10 s, then silent from 10.5 s, past its grace.
        let closed = (8.0..10.0).contains(&secs);
        if closed == game_open {
            game_open = !closed;
            if closed {
                plain.game_closed(game);
                gated.game_closed(game);
            }
        }
        // The gear deployed just before, so its LED shows green through the dropout, until the closing lets go.
        if (7.0..7.6).contains(&secs) {
            state.insert(game_keys[0], InputValue::Button(true));
        }
        let game_offline = closed
            || (2.0..2.6).contains(&secs)
            || (7.6..8.0).contains(&secs)
            || (10.5..19.8).contains(&secs);
        for k in &game_keys {
            if game_offline {
                state.remove(k);
            } else {
                state.entry(*k).or_insert(match k.control {
                    Control::Button(_) => InputValue::Button(false),
                    _ => InputValue::Axis(-1.0),
                });
            }
        }
        // The game away and back, and macros stopped as it leaves (Q11): the macro button held just before, so one runs.
        if !extra_offline && (6.8..7.5).contains(&(secs % 9.0)) {
            state.insert(macro_button, InputValue::Button(true));
        }
        let now_away = (secs % 9.0) > 7.5;
        if now_away != away {
            away = now_away;
            if away {
                assert_eq!(plain.stop_macros(), gated.stop_macros());
            }
            plain.set_away(away);
            gated.set_away(away);
        }
        let expected = plain.step(&profile, &state, now);
        buffer.clone_from(&state);
        gate.step(&mut gated, &profile, &mut buffer, now, true);
        let (_, got) = gate.parts().expect("stepped");
        if gated.game_state() != config {
            config = gated.game_state();
            on_wait += u64::from(state == before);
        }
        before.clone_from(&state);
        assert!(
            same(got, &expected),
            "at {now:?}: {}",
            differences(got, &expected)
        );
    }
    let (stepped, skipped) = gate.take_counts();
    println!(
        "{wakes} wakes: {stepped} stepped, {skipped} skipped, {on_wait} configs taken at a wait's end"
    );
    assert_eq!(stepped + skipped, wakes);
    (stepped, skipped, on_wait)
}

/// Several walks: one alone misses a case now and then (a broken gate passed one of them). The skip must really
/// skip, over all of them (one walk can keep a smoothed axis easing or a blink over a sequence most of the time).
fn skip_walks(size: Size, seconds: u64, walks: u64) {
    let (mut stepped, mut skipped, mut on_wait) = (0, 0, 0);
    for seed in 1..=walks {
        let (st, sk, w) = skip_changes_nothing(size, seconds, seed);
        stepped += st;
        skipped += sk;
        on_wait += w;
    }
    assert!(
        on_wait > 0,
        "a game state config taken at a wait's end, nothing else moving (M17)"
    );
    assert!(
        skipped > stepped,
        "the skip must really skip: {skipped} skipped, {stepped} stepped"
    );
}

#[test]
fn the_step_skip_changes_no_output() {
    skip_walks(REAL, 20, 6);
}

#[test]
#[ignore = "slow in debug: run in release with the benchmark"]
fn the_step_skip_changes_no_output_crazy() {
    skip_walks(CRAZY, 30, 6);
}

/// The long walks: the two holes only they found (a sequence's color under a blink, a handover's last rounding) stay
/// caught (the second also by its own test, in `eval::axes`). About 6 s in release.
#[test]
#[ignore = "slow: run in release with the benchmark"]
fn the_step_skip_changes_no_output_long() {
    skip_walks(REAL, 60, 10);
}

#[test]
fn benchmark_profiles_are_valid() {
    // Checked in every test run (debug too), so a format change can't silently break the benchmark.
    for size in [REAL, CRAZY] {
        let profile = parse_profile(&profile_text(size)).unwrap();
        assert!(
            profile.stacks.len() >= size.devices * (size.axes_per_device + size.buttons_per_device)
        );
        assert_eq!(profile.merges.len(), size.merges.min(size.devices));
        assert_eq!(profile.stepped.len(), size.stepped);
        let cycles = (profile.stacks.iter().flat_map(|s| &s.actions))
            .filter(|a| matches!(a.kind, sidestick_core::profile::ActionKind::Cycle { .. }))
            .count();
        assert_eq!(cycles, size.cycles, "every cycle placed");
        // The saturations and the trims have their own (DESIGN.md "A built-in screen").
        let modifiers = size.saturated + size.trimmed.min(size.stepped);
        let screens = size.screens + size.stepped + size.game_numbers + modifiers;
        assert_eq!(profile.screens().count(), screens);
    }
}

/// One numbering: parsed seeded (the engine's copy now), the game inputs the profile reads, by name, are exactly the
/// ones the unseeded parse numbered (what was fed before), on both benchmark profiles.
#[test]
fn seeded_reads_are_what_the_unseeded_parse_numbered() {
    for size in [REAL, CRAZY] {
        let text = profile_text(size);
        let plain = parse_profile(&text).unwrap();
        let seeded = sidestick_core::config::parse_profile_seeded(&text, &[full_list()]).unwrap();
        let mut read: Vec<String> = (seeded.game_reads().into_iter())
            .map(|i| format!("{:?}", seeded.game_name(i).unwrap().1))
            .collect();
        let mut numbered: Vec<String> = (plain.games.iter())
            .flat_map(|g| g.inputs().map(|(_, name)| format!("{name:?}")))
            .collect();
        read.sort();
        numbered.sort();
        assert!(!read.is_empty());
        assert_eq!(read, numbered);
    }
}

/// What differs between two outputs, field by field (the whole of each is too long to read).
fn differences(
    got: &sidestick_core::eval::Outputs,
    expected: &sidestick_core::eval::Outputs,
) -> String {
    let mut text = String::new();
    macro_rules! map {
        ($field:ident) => {
            for (k, v) in &expected.$field {
                if got.$field.get(k) != Some(v) {
                    let _ = write!(
                        text,
                        "\n  {}: {k:?} skipped {:?}, stepped {v:?}",
                        stringify!($field),
                        got.$field.get(k)
                    );
                }
            }
            for (k, v) in &got.$field {
                if !expected.$field.contains_key(k) {
                    let _ = write!(
                        text,
                        "\n  {}: {k:?} skipped {v:?}, stepped none",
                        stringify!($field)
                    );
                }
            }
        };
    }
    map!(axes);
    map!(buttons);
    map!(hats);
    map!(keys);
    map!(mouse);
    map!(leds);
    map!(screens);
    for (name, a, b) in [
        (
            "wheel",
            format!("{}", got.wheel),
            format!("{}", expected.wheel),
        ),
        (
            "brightness",
            format!("{}", got.brightness),
            format!("{}", expected.brightness),
        ),
        (
            "led_since",
            format!(
                "{:?}",
                got.led_since
                    .iter()
                    .filter(|e| !expected.led_since.contains(e))
                    .collect::<Vec<_>>()
            ),
            format!(
                "{:?}",
                expected
                    .led_since
                    .iter()
                    .filter(|e| !got.led_since.contains(e))
                    .collect::<Vec<_>>()
            ),
        ),
        (
            "led_under",
            format!("{:?}", got.led_under),
            format!("{:?}", expected.led_under),
        ),
    ] {
        if a != b {
            let _ = write!(text, "\n  {name}: skipped {a}, stepped {b}");
        }
    }
    text
}

/// Equal outputs, as the LED thread reads them: `led_since` by each LED's last entry ([`Outputs::led_start`]), its
/// order otherwise free (pushed as the LEDs are set, in a map's order that differs between two evaluators).
fn same(a: &sidestick_core::eval::Outputs, b: &sidestick_core::eval::Outputs) -> bool {
    let starts = |o: &sidestick_core::eval::Outputs| -> std::collections::BTreeMap<_, _> {
        o.led_since
            .iter()
            .map(|&(led, _)| (led, o.led_start(led)))
            .collect()
    };
    let bare = |o: &sidestick_core::eval::Outputs| sidestick_core::eval::Outputs {
        led_since: Vec::new(),
        ..o.clone()
    };
    bare(a) == bare(b) && starts(a) == starts(b)
}

/// The game add-on's whole list, as its list file seeds it: 256 values, 64 states of 4 values and 16 numbers in knots (528 names), the last
/// first, so the profile's names land far from where it would number them unseeded.
fn full_list() -> sidestick_core::game::GameInputs {
    let mut g = sidestick_core::game::GameInputs::new(GAME);
    for v in (0..256).rev() {
        g.value(&format!("v{v}"));
    }
    for s in (0..64).rev() {
        for value in STATE_VALUES {
            g.state(&format!("s{s}"), value);
        }
    }
    for n in (0..16).rev() {
        g.number(&format!("n{n}"));
        let last = g.numbers.last_mut().unwrap();
        last.unit = Some("knots".into());
        last.margin = Some(5.0);
    }
    // Held commands (holdable, "while held"): a level on their buttons and their macro steps (c0 one-shot, c1 held).
    for c in [1, 5, 9] {
        g.marks
            .push((format!("c{c}"), sidestick_core::game::addon::Mark::Holdable));
    }
    add_values(&mut g);
    g
}

/// The add-on's values (value commands), what the profile sets, holds and steps last among thirty.
fn add_values(g: &mut sidestick_core::game::GameInputs) {
    use sidestick_core::game::value::{Amount, Does, Span, ValueCommand};
    let a = |v: f64| Amount::new(v).unwrap();
    for n in (0..10).rev() {
        for (what, does) in [
            ("set", Does::Set(a(0.0))),
            ("hold", Does::Hold(a(100.0))),
            ("step", Does::Step(a(5.0))),
        ] {
            g.value_commands.push(ValueCommand {
                key: format!("{what}_{n}"),
                event: format!("{}_{n}", what.to_uppercase()),
                category: None,
                unit: "°".into(),
                span: Span {
                    low: a(0.0),
                    high: a(359.0),
                    least: a(1.0),
                    round: true,
                },
                does: vec![does],
                rest: a(0.0),
                covers: Vec::new(),
                switch: false,
                same: Vec::new(),
                start: false,
                own: None,
            });
        }
    }
}

/// The value commands really play in the timings: nothing in either profile is left without its number or its value.
#[test]
fn the_benchmarks_values_play() {
    for size in [REAL, CRAZY] {
        let text = profile_text(size);
        let p = sidestick_core::config::parse_profile_seeded(&text, &[full_list()]).unwrap();
        assert_eq!(p.value_problems(), []);
        for does in ["set = 33", "hold = 60", "step = -5"] {
            assert!(text.contains(does), "{does}");
        }
    }
}
