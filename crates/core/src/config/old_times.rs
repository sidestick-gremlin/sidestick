//! Profiles from before the default times (format 1) wrote every wait and repeat with its number, and most blinks: one
//! left at the default can't be told from the same number typed. So one at exactly the app's own default of then reads as
//! at the default. Once: the file is written in the new format at its next save, where such a number is the user's own.
//!
//! The times left out at the default (a pulse, a long press, a strip's seconds, smoothing) were dropped at the next save when
//! written with its number: the same there. A macro's tap always knew the two apart.

use toml::{Table, Value};

use super::file_time::DEFAULT;

/// The defaults of format 1, for good: never today's.
const MACRO_WAIT: i64 = 200;
const MACRO_REPEAT: i64 = 500;
const LED_WAIT: i64 = 1000;
const SLOW: i64 = 1000;
const FAST: i64 = 400;

/// Left out at the default, and what they were then.
const LEFT_OUT: [(&str, i64); 4] = [
    ("pulse_ms", 90),
    ("press_ms", 300),
    ("stays_ms", 1500),
    ("smoothing_ms", 150),
];

/// Every time of a format 1 file (a profile, a preset, a signal, parked stacks) at the default of then, said so.
pub(crate) fn at_the_default(table: &mut Table) {
    let blink = match table.get("blink_ms").and_then(Value::as_integer) {
        Some(SLOW) => Some("slow"),
        Some(FAST) => Some("fast"),
        _ => None,
    };
    if let Some(blink) = blink {
        table.remove("blink_ms");
        table.insert("blink".into(), Value::String(blink.into()));
    }
    for (key, ms) in LEFT_OUT {
        if table.get(key).and_then(Value::as_integer) == Some(ms) {
            table.remove(key);
        }
    }
    replace(table, "repeat_ms", MACRO_REPEAT);
    for (key, value) in table.iter_mut() {
        let wait = match key.as_str() {
            "steps" => Some(MACRO_WAIT),
            "leds" | "leds_off" | "light" => Some(LED_WAIT),
            _ => None,
        };
        match value {
            Value::Table(t) => at_the_default(t),
            Value::Array(list) => {
                for t in list.iter_mut().filter_map(Value::as_table_mut) {
                    if let Some(ms) = wait {
                        at_the_default_wait(t, ms);
                    }
                    at_the_default(t);
                }
            }
            _ => {}
        }
    }
}

/// A line that waits `ms`, a wait linked to the game's fallback too. One recording made says how long the hand took.
fn at_the_default_wait(line: &mut Table, ms: i64) {
    if line.get("recorded").and_then(Value::as_bool) != Some(true) {
        replace(line, "wait_ms", ms);
    }
    if let Some(Value::Table(linked)) = line.get_mut("wait") {
        replace(linked, "ms", ms);
    }
}

fn replace(table: &mut Table, key: &str, ms: i64) {
    if table.get(key).and_then(Value::as_integer) == Some(ms) {
        table.insert(key.into(), Value::String(DEFAULT.into()));
    }
}
