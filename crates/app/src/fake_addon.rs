//! `sidestick fake-addon` (hidden): a telemetry add-on playing a script, so the game telemetry is built and tried
//! with no game (IDEAS.md "Game readers: the shape", point 11). It speaks the add-on's wire
//! ([`sidestick_core::game::link`]) on its stdout and ends when its stdin closes, as a real one must.
//!
//! The script, from its start: the hull rising and falling over 20 s (0 … 100 %), the shields a slower wave; the airspeed
//! 0 … 300 knots and back over 30 s (a number); the gear
//! retracted 4 s, deploying 2 s, deployed 4 s, retracting 2 s, again; seated as pilot 30 s, then standing 10 s; a
//! loading screen ("quiet loading") 3 s in every minute, from 45 s. About 17 updates a second, a heartbeat each 250 ms.
//! Started by `run` with `SIDESTICK_FAKE_GAME` (a dev build: COMMANDS.md).

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sidestick_core::game::value::{Amount, ValueCommand};

/// How often the values are sent: about 17 a second, as Star Citizen's telemetry.
const TICK: Duration = Duration::from_millis(60);
const BEAT: Duration = Duration::from_millis(250);

/// What the script does besides playing: the game closing, or the add-on crashing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Script {
    /// Says `closed` after this many seconds (the game closed), then `hello` again 5 s later (started again).
    pub close_after: Option<u64>,
    /// Ends without a word after this many seconds (a crash: its stdout closes, its heartbeat stops).
    pub die_after: Option<u64>,
    /// Says this wire version in its `hello` instead of ours: another version, too old or too new.
    pub wire: Option<u32>,
    /// Needs a file it can't find (`[needs]`, "Can't find the fake's file → Find it…"): ends with the exit code at once
    /// unless started with `--needs` naming a file that's there. Any file named `fake.dll` will do.
    pub needs: bool,
    /// With `needs`: the file found but refused ("Can't load the fake's file"), the other exit code (`wont-load`).
    pub wont_load: bool,
}

impl Script {
    /// From `SIDESTICK_FAKE_GAME`'s words: `close-after=30`, `die-after=20`, `wire=2`, `needs`, `wont-load` (anything else
    /// ignored).
    pub fn from_words(words: &str) -> Self {
        let mut script = Self::default();
        for word in words.split_whitespace() {
            let secs = |w: &str, k: &str| w.strip_prefix(k).and_then(|n| n.parse().ok());
            if let Some(n) = secs(word, "close-after=") {
                script.close_after = Some(n);
            }
            if let Some(n) = secs(word, "die-after=") {
                script.die_after = Some(n);
            }
            if let Some(n) = word.strip_prefix("wire=").and_then(|n| n.parse().ok()) {
                script.wire = Some(n);
            }
            script.needs |= word == "needs" || word == "wont-load";
            script.wont_load |= word == "wont-load";
        }
        script
    }

    /// As arguments for `fake-addon`.
    pub fn args(self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(n) = self.close_after {
            args.extend(["--close-after".to_string(), n.to_string()]);
        }
        if let Some(n) = self.die_after {
            args.extend(["--die-after".to_string(), n.to_string()]);
        }
        if let Some(n) = self.wire {
            args.extend(["--wire".to_string(), n.to_string()]);
        }
        if self.needs {
            args.push("--needs-file".to_string());
        }
        if self.wont_load {
            args.push("--wont-load".to_string());
        }
        args
    }
}

/// The signature the fake add-on gives: a profile reads it as `game = "fake"`.
pub const SIGNATURE: &str = "fake";

/// Its list file: what `SIDESTICK_FAKE_GAME` gives the supervisor, and the `addon.toml` of a test's `addons\fake` folder
/// (beside a copy of the dev build named `fake-addon.exe`, which runs as the fake: main.rs).
pub const LIST_FILE: &str = r#"format = 11
signature = "fake"
version = "1.0"
needs_sidestick = "this one"
game = "Fake game"
reads = "1.0"
exe = "fake-addon.exe"
typed_names = true
typed_commands = true
# As MSFS: its events have no stop, so no "held" to pick.
command_ways = ["one-shot", "while-held"]

[[control_category]]
key = "lights"
name = "Lights"
words = ["LIGHT"]

[[control_category]]
key = "trim"
name = "Trim"
words = ["TRIM"]

[[control_category]]
key = "engine"
name = "Engines"
words = ["THROTTLE", "ENGINE"]
pages = ["Engine page"]

[value_names]
starts = ["AXIS"]
parts = ["SET"]

# Values of the user's own (format 11), any name but one with NOPE in it.
[typed_values]
variables = ["L:"]

[typed_form]
example = "L:FAKE_LEVER"
command_example = "FAKE_LIGHTS_TOGGLE"
unit_hint = "the fake's unit: number"
unchecked = ["Z:"]
unchecked_hint = "The fake answers 0 to a Z: name it doesn't have: move the control and watch."
same_reading = "Did the lever move? Check the name."

[[value]]
key = "hull"
name = "Hull"

[[value]]
key = "shields"
name = "Shields"

# What the fake game's throttle is at, as SideStick's `axis throttle` set it (output to the game, its axes), 0 to 100.
[[value]]
key = "throttle-now"
name = "Throttle, as the game has it"

[[state]]
key = "gear"
name = "Landing gear"
values = ["retracted", "deploying", "deployed", "retracting"]

[[state]]
key = "seat"
name = "Seat"
values = ["pilot", "standing"]

[[state]]
key = "lights"
name = "Lights"
values = ["off", "on"]

# Held commands (format 8): `boost` held from `start` to `stop`, said back as this state; `trim_up` repeated by the
# fake while held, its trim climbing one step every 100 ms (never while it says "loading": the add-on's pause).
[[state]]
key = "boost"
name = "Boost"
values = ["off", "on"]

[[value]]
key = "trim-now"
name = "Trim, as the game has it"

[[number]]
key = "airspeed"
name = "Airspeed"
unit = "knots"
margin = 5
shown = "kt"

# What the fake game's values are at, as SideStick set, held or stepped them (value commands).
[[number]]
key = "flaps-now"
name = "Flaps, as the game has them"
unit = "percent"
margin = 1
shown = "%"

[[number]]
key = "brake-now"
name = "Brake, as the game has it"
unit = "percent"
margin = 1
shown = "%"

[[number]]
key = "heading-now"
name = "Heading, as the game has it"
unit = "degrees"
margin = 0
shown = "°"

[[number]]
key = "aileron-trim-now"
name = "Aileron trim, as the game has it"
unit = "percent"
margin = 0
shown = "%"

[[number]]
key = "beacon-now"
name = "Beacon, 1 for on"
unit = "number"
margin = 0

# The last number any value of the user's own was given (each reads back under its own name too: "L:FAKE_DIAL").
[[number]]
key = "own-now"
name = "Your own value, as the game has it"
unit = "number"
margin = 0

[[value_command]]
key = "flaps"
event = "FAKE_FLAPS_SET"
unit = "%"
range = [0, 100]
does = [{ set = 50 }]
same = ["AXIS_FAKE_FLAPS_SET"]

[[value_command]]
key = "brake"
event = "FAKE_BRAKE_SET"
unit = "%"
range = [0, 100]
does = [{ hold = 100 }, { set = 100 }]
start = true

[[value_command]]
key = "heading"
event = "FAKE_HEADING_SET"
unit = "°"
range = [0, 359]
round = true
does = [{ step = 5 }, { set = 0 }]

[[value_command]]
key = "aileron-trim"
event = "FAKE_AILERON_TRIM_SET"
category = "Trim"
unit = "%"
range = [-100, 100]
least = 0.1
does = [{ step = 0.2 }, { set = 0 }]

[[value_command]]
key = "beacon"
event = "FAKE_BEACON_LIGHTS_SET"
category = "Lights"
switch = true
does = [{ set = 1 }]

[[command]]
key = "lights_toggle"
event = "FAKE_LIGHTS_TOGGLE"
name = "Toggle the lights"
category = "Lights"

[[command]]
key = "boost"
name = "Boost"
mark = "holdable"

[[command]]
key = "trim_up"
event = "FAKE_TRIM_UP"
name = "Trim up"
mark = "while-held"

[[command]]
key = "missing"
name = "A command the fake game doesn't have"

[[axis]]
key = "throttle"
event = "AXIS_FAKE_THROTTLE_SET"
name = "Throttle"
rest = -1.0
category = "Engines"

[[axis]]
key = "ailerons"
name = "Ailerons"
category = "Flight controls"
"#;

/// Its catalogue, as an add-on ships one beside its list file: what "Add a control…" offers with the fake. Handmade; its
/// game knows [`FAKE_COMMAND`] and [`FAKE_TRIM`] only.
pub const CATALOGUE: &str = r#"format = 1
sims = ["1.0"]
docs = "https://example.com/"

[[command_category]]
name = "Lights page"
page = "lights"
sends = [{ name = "FAKE_LIGHTS_TOGGLE" }, { name = "FAKE_CABIN_LIGHTS" }, { name = "FAKE_LIGHTS_SET", value = true }]

[[command_category]]
name = "Engine page"
page = "engine"
sends = [{ name = "FAKE_STARTER" }, { name = "AXIS_FAKE_THROTTLE_SET", value = true }, { name = "FAKE_TRIM_UP" }]

[[command_category]]
name = "Values page"
page = "values"
sends = [{ name = "FAKE_FLAPS_SET", value = true }, { name = "AXIS_FAKE_FLAPS_SET", value = true }, { name = "FAKE_BRAKE_SET", value = true }, { name = "FAKE_HEADING_SET", value = true }, { name = "FAKE_AILERON_TRIM_SET", value = true }, { name = "FAKE_BEACON_LIGHTS_SET", value = true }, { name = "FAKE_MIXTURE_SET", value = true }]
"#;

/// The fake's `[needs]` (the `needs` script): a file named `fake.dll`, anywhere.
pub fn needs() -> sidestick_core::game::addon::Needs {
    sidestick_core::game::addon::Needs {
        file: "fake.dll".into(),
        name: "fake.dll".into(),
    }
}

/// The exit code the `needs` script ends with at its start, if any: none there (or none passed), "can't find"; there
/// with `wont-load`, "can't load"; there, none (it runs). `on_disk`: whether the file `--needs` names is there.
pub fn needs_exit(needs: bool, wont_load: bool, on_disk: bool) -> Option<i32> {
    use sidestick_core::game::addon::{CANT_LOAD_ITS_FILE, NEEDS_ITS_FILE};
    match (needs, on_disk) {
        (false, _) => None,
        (true, false) => Some(NEEDS_ITS_FILE),
        (true, true) => wont_load.then_some(CANT_LOAD_ITS_FILE),
    }
}

/// [`LIST_FILE`], read.
pub fn list_file() -> sidestick_core::game::addon::AddonFile {
    sidestick_core::game::addon::AddonFile::parse(LIST_FILE).expect("the fake's list file reads")
}

/// The lines the game says at `t` since its `hello` (the list, then the values), given what it said last time
/// (`sent`: the gear's and the seat's value, the quiet). Pure, for the test.
pub fn script_lines(t: Duration, sent: &mut Sent, wire: Option<u32>, lights: bool) -> Vec<String> {
    let mut lines = Vec::new();
    if !sent.listed {
        sent.listed = true;
        lines.push(format!(
            "hello {} {SIGNATURE}",
            wire.unwrap_or(sidestick_core::game::link::VERSION)
        ));
        lines.push("value hull 0 100".into());
        lines.push("value shields 0 100".into());
        lines.push("value throttle-now 0 100".into());
        lines.push("state gear retracted deploying deployed retracting".into());
        lines.push("state seat pilot standing".into());
        lines.push("number airspeed knots".into());
        lines.push("state lights off on".into());
        lines.push("state boost off on".into());
        lines.push("value trim-now 0 100".into());
        lines.push("number own-now number".into());
        for v in &list_file().value_commands {
            let unit = match v.unit.as_str() {
                "%" => "percent",
                "°" => "degrees",
                _ => "number",
            };
            lines.push(format!("number {}-now {unit}", v.key));
        }
        // Its game doesn't have one of its listed commands: said at connect, as the MSFS add-on checks its own.
        lines.push("unknown missing".into());
    }
    let s = t.as_secs_f64();
    let loading = (45.0..48.0).contains(&(s % 60.0));
    if loading != sent.loading {
        sent.loading = loading;
        lines.push(if loading { "quiet loading" } else { "live" }.into());
    }
    if loading {
        return lines;
    }
    let wave = |period: f64| 50.0 - 50.0 * (std::f64::consts::TAU * s / period).cos();
    lines.push(format!("set hull {:.1}", wave(20.0)));
    lines.push(format!("set shields {:.1}", wave(47.0)));
    lines.push(format!("set airspeed {:.1}", 3.0 * wave(30.0)));
    let gear = match s % 12.0 {
        x if x < 4.0 => "retracted",
        x if x < 6.0 => "deploying",
        x if x < 10.0 => "deployed",
        _ => "retracting",
    };
    let seat = if s % 40.0 < 30.0 { "pilot" } else { "standing" };
    // The lights: toggled by SideStick's `send lights_toggle` (output to the game), never by the script.
    let lights = if lights { "on" } else { "off" };
    // A state is said when it changes (and once at the start), as an add-on would.
    for (key, now, last) in [
        ("gear", gear, &mut sent.gear),
        ("seat", seat, &mut sent.seat),
        ("lights", lights, &mut sent.lights),
    ] {
        if last.as_deref() != Some(now) {
            *last = Some(now.to_string());
            lines.push(format!("set {key} {now}"));
        }
    }
    lines
}

/// The names of the user's the fake game knows ("Type a name"), and what each reads at `s` seconds: a three-position
/// lever (0 for 4 s, moving 1 s, 1 for 3 s, moving 1 s, 2 for 3 s), a shield 0 … 1 over 25 s, a number 0 … 100 over 15 s.
/// A `Z:` name reads 0 (as MSFS's `L:`: its list says it can't check them). Any other name: unknown.
pub fn typed_value(name: &str, s: f64) -> Option<f64> {
    let wave = |period: f64| 0.5 - 0.5 * (std::f64::consts::TAU * s / period).cos();
    if name.starts_with("Z:") {
        return Some(0.0);
    }
    match name {
        "L:FAKE_LEVER" => Some(match s % 12.0 {
            x if x < 4.0 => 0.0,
            x if x < 5.0 => 0.5,
            x if x < 8.0 => 1.0,
            x if x < 9.0 => 1.5,
            _ => 2.0,
        }),
        "L:FAKE_SHIELD" => Some((wave(25.0) * 1000.0).round() / 1000.0),
        "FAKE N1" => Some((100.0 * wave(15.0)).round()),
        _ => None,
    }
}

/// The lines for the names SideStick asks for (`watches`: key and name), at `t` since the `hello`: a value when it
/// changes (`own`: what a value of the user's own of that name was given, before the script's), `unknown` once for a name the fake game doesn't know. `said`: what was said last, by key.
pub fn typed_lines(
    t: Duration,
    watches: &[(String, String)],
    said: &mut BTreeMap<String, Option<f64>>,
    own: impl Fn(&str) -> Option<f64>,
) -> Vec<String> {
    let mut lines = Vec::new();
    said.retain(|k, _| watches.iter().any(|(w, _)| w == k));
    for (key, name) in watches {
        let now = own(name).or_else(|| typed_value(name, t.as_secs_f64()));
        if said.get(key) != Some(&now) {
            said.insert(key.clone(), now);
            lines.push(match now {
                Some(v) => format!("set {key} {v}"),
                None => format!("unknown {key}"),
            });
        }
    }
    lines
}

/// One line of our stdin: SideStick's `watch typed-3 <name>|<unit>` adds (or replaces) a name, `forget typed-3` drops it.
pub fn take_ask(line: &str, watches: &mut Vec<(String, String)>) {
    let mut words = line.splitn(3, ' ');
    match (words.next(), words.next(), words.next()) {
        (Some("watch"), Some(key), Some(rest)) => {
            let name = rest
                .split('|')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            watches.retain(|(k, _)| k != key);
            watches.push((key.to_string(), name));
        }
        (Some("forget"), Some(key), None) => watches.retain(|(k, _)| k != key),
        _ => {}
    }
}

/// The commands the fake game knows by name (`map typed-4 FAKE_LIGHTS_TOGGLE`, case aside), its list's events: the first
/// toggles the lights, the other climbs the trim.
pub const FAKE_COMMAND: &str = "FAKE_LIGHTS_TOGGLE";
pub const FAKE_TRIM: &str = "FAKE_TRIM_UP";

/// SideStick's `map typed-4 <name>` (a command of the user's): the fake's own kept in `maps`, by key and name; any other name
/// goes to `watches`, where the fake game doesn't know it (`unknown typed-4` said once). True: it was a `map`.
pub fn take_map(
    line: &str,
    maps: &mut Vec<(String, &'static str)>,
    watches: &mut Vec<(String, String)>,
) -> bool {
    let Some((key, name)) = line.strip_prefix("map ").and_then(|r| r.split_once(' ')) else {
        return false;
    };
    maps.retain(|(k, _)| k != key);
    watches.retain(|(k, _)| k != key);
    let known = |n: &&'static str| n.eq_ignore_ascii_case(name.trim());
    match [FAKE_COMMAND, FAKE_TRIM].into_iter().find(known) {
        Some(own) => maps.push((key.to_string(), own)),
        None => watches.push((key.to_string(), name.trim().to_string())),
    }
    true
}

/// A game command SideStick sends (`send <key>`, output to the game): its key; the fake game takes `lights_toggle`.
pub fn take_send(line: &str) -> Option<&str> {
    line.strip_prefix("send ").map(str::trim)
}

/// A game axis SideStick sets (`axis <key> <value>`, output to the game, its axes): its key and value, -1 to 1.
pub fn take_axis(line: &str) -> Option<(&str, f64)> {
    let (key, value) = line.strip_prefix("axis ")?.split_once(' ')?;
    Some((key, value.trim().parse().ok()?))
}

/// The fake game's throttle as SideStick set it, said back as `throttle-now` (0 to 100) when it changes.
pub fn throttle_lines(sent: &mut Sent, throttle: Option<f64>) -> Option<String> {
    let now = format!("{:.1}", (throttle? + 1.0) * 50.0);
    (sent.throttle.as_deref() != Some(now.as_str())).then(|| {
        sent.throttle = Some(now.clone());
        format!("set throttle-now {now}")
    })
}

/// What SideStick holds in the fake game (held commands, format 8): `start` and `stop` of `boost` (a holdable), of `trim_up`
/// (repeated while held: its trim climbs) and of a command of the user's mapped to [`FAKE_COMMAND`] (the lights on while held).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Held {
    pub boost: bool,
    pub trim_up: bool,
    pub typed: bool,
    /// The trim, 0 to 100, one step each [`TRIM_EVERY`] while `trim_up` is held and the game isn't quiet.
    pub trim: f64,
}

/// How often the fake repeats a "while held" command: its game's rate (MSFS's brakes, measured: 100 ms).
pub const TRIM_EVERY: Duration = Duration::from_millis(100);

/// SideStick's `start <key>` or `stop <key>` (a held command): applied to `held`. True: it was one. A start of what's already
/// held changes nothing (SideStick tells them again at a connect).
pub fn take_held(line: &str, maps: &[(String, &str)], held: &mut Held) -> bool {
    let (on, key) = match line.split_once(' ') {
        Some(("start", key)) => (true, key.trim()),
        Some(("stop", key)) => (false, key.trim()),
        _ => return false,
    };
    let mapped = maps.iter().find(|(k, _)| k == key).map(|(_, name)| *name);
    match mapped.unwrap_or(key) {
        "boost" => held.boost = on,
        "trim_up" | FAKE_TRIM => held.trim_up = on,
        FAKE_COMMAND => held.typed = on,
        _ => {}
    }
    true
}

/// The fake game's values, as a real add-on keeps them (value commands): what each is at, what a button holds, where its
/// axis stands. The add-on's harder parts aren't played (a real move of the axis, `covers`: the MSFS add-on's).
#[derive(Debug, Default)]
pub struct Values {
    now: BTreeMap<String, Amount>,
    held: BTreeMap<String, Amount>,
    axis: BTreeMap<String, Amount>,
    said: BTreeMap<String, Amount>,
    /// The user's own, by their keys: named by `value`, an axis's ends by `ends`.
    own: BTreeMap<String, OwnValue>,
    /// The last number one of those was given.
    last_own: Option<Amount>,
    /// The game is loading: a step is dropped, never played later; a set and a hold go (K12).
    pub quiet: bool,
}

/// A value of the user's own in the fake game: its numbers raw, never held to its ends.
#[derive(Debug, Clone, Default)]
struct OwnValue {
    name: String,
    /// The lowest, the highest and where it rests, an axis's.
    ends: (f64, f64, f64),
    held: Option<(f64, f64)>,
    axis: Option<f64>,
    now: f64,
}

impl Values {
    /// SideStick's lines on a value of the user's own (format 11): `value typed-5 <name>`, `ends`, then as any value. A name with
    /// NOPE in it isn't the fake game's: `unknown typed-5`, in the answer. None: a line for something else.
    pub fn take_own(&mut self, line: &str) -> Option<Option<String>> {
        if let Some((key, name)) = line.strip_prefix("value ").and_then(|r| r.split_once(' ')) {
            let own = self.own.entry(key.into()).or_default();
            own.name = name.trim().into();
            return Some((name.contains("NOPE")).then(|| format!("unknown {key}")));
        }
        let mut words = line.split_whitespace();
        let (verb, key) = (words.next()?, words.next()?);
        let own = self.own.get_mut(key)?;
        let n: Vec<f64> = words.filter_map(|w| w.parse().ok()).collect();
        let at = |own: &OwnValue, a: f64| own.ends.0 + (a + 1.0) / 2.0 * (own.ends.1 - own.ends.0);
        let to = match (verb, &n[..]) {
            ("ends", &[low, high, rest]) => {
                own.ends = (low, high, rest);
                own.axis.map(|a| at(own, a))
            }
            ("put", &[to]) => Some(to),
            ("start", &[to, then]) => {
                own.held = Some((to, then));
                own.now = to;
                Some(to)
            }
            // Its axis takes back, else where the hold said it lets go.
            ("stop", &[]) => {
                let then = own.held.take().map(|h| h.1);
                own.axis.map(|a| at(own, a)).or(then)
            }
            ("axis", &[a]) => {
                own.axis = Some(a);
                Some(at(own, a))
            }
            _ => None,
        };
        if let Some(to) = to.filter(|_| own.held.is_none() || verb == "start") {
            own.now = to;
            self.last_own = Amount::new(to);
        }
        Some(None)
    }

    /// What the fake game has for a value of the user's own, by its name.
    pub fn own_now(&self, name: &str) -> Option<f64> {
        (self.own.values())
            .find(|o| o.name.eq_ignore_ascii_case(name))
            .map(|o| o.now)
    }

    /// SideStick's `put`, `step`, `start`, `stop` or `axis` on one of the values. False: a line for something else.
    pub fn take(&mut self, line: &str, list: &[ValueCommand]) -> bool {
        let words: Vec<&str> = line.split_whitespace().collect();
        let [verb, key, rest @ ..] = words.as_slice() else {
            return false;
        };
        let Some(v) = list.iter().find(|v| v.key == *key) else {
            return false;
        };
        let number = rest.first().and_then(|n| n.parse::<f64>().ok());
        let now = self.now.get(*key).copied().unwrap_or(v.rest);
        let to = match (*verb, number.and_then(Amount::new)) {
            ("put", Some(n)) if !self.held.contains_key(*key) => v.span.fit(n),
            ("step", Some(by)) if !self.held.contains_key(*key) && !self.quiet => {
                v.span.step(now, by, rest.get(1) == Some(&"wrap"))
            }
            // A second `start` changes the number.
            ("start", Some(n)) => {
                let n = v.span.fit(n);
                self.held.insert(key.to_string(), n);
                n
            }
            ("stop", None) => {
                self.held.remove(*key);
                self.axis.get(*key).copied().unwrap_or(v.rest)
            }
            ("axis", _) => {
                let (low, high) = (v.span.low.as_f64(), v.span.high.as_f64());
                let at = number.map(|n| low + (n + 1.0) / 2.0 * (high - low));
                let Some(at) = at.and_then(Amount::new) else {
                    return true;
                };
                self.axis.insert(key.to_string(), at);
                if self.held.contains_key(*key) {
                    return true;
                }
                at
            }
            _ => return true,
        };
        self.now.insert(key.to_string(), to);
        true
    }

    /// Each value said back when it changes; `all`: the game just started, every one.
    pub fn lines(&mut self, list: &[ValueCommand], all: bool) -> Vec<String> {
        if all {
            self.said.clear();
        }
        let mut lines = Vec::new();
        let last = self.last_own.unwrap_or(Amount::ZERO);
        if self.said.insert("own".into(), last) != Some(last) {
            lines.push(format!("set own-now {last}"));
        }
        for v in list {
            let now = self.now.get(&v.key).copied().unwrap_or(v.rest);
            if self.said.insert(v.key.clone(), now) != Some(now) {
                lines.push(format!("set {}-now {now}", v.key));
            }
        }
        lines
    }
}

/// The boost and the trim said back when they change, as an add-on would.
pub fn held_lines(sent: &mut Sent, held: &Held) -> Vec<String> {
    let mut lines = Vec::new();
    let boost = if held.boost { "on" } else { "off" };
    if sent.boost.as_deref() != Some(boost) {
        sent.boost = Some(boost.into());
        lines.push(format!("set boost {boost}"));
    }
    let trim = format!("{:.1}", held.trim);
    if sent.trim.as_deref() != Some(trim.as_str()) {
        lines.push(format!("set trim-now {trim}"));
        sent.trim = Some(trim);
    }
    lines
}

/// What the script said last.
#[derive(Debug, Default)]
pub struct Sent {
    boost: Option<String>,
    trim: Option<String>,
    throttle: Option<String>,
    listed: bool,
    loading: bool,
    gear: Option<String>,
    seat: Option<String>,
    lights: Option<String>,
}

/// Plays the script on stdout until stdin closes, or the script ends it.
pub fn fake_addon_main(script: Script) {
    // Our stdin closing (`run` stopped or died) ends us, as it must end a real add-on. Its lines: the names asked for.
    // The lights, toggled by `send lights_toggle` (output to the game): said back as its `lights` state.
    let lights = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // Its throttle, set by `axis throttle <value>` (output to the game, its axes): said back as `throttle-now`.
    let throttle: Arc<Mutex<Option<f64>>> = Arc::default();
    // What SideStick holds (held commands): `start` and `stop`.
    let held: Arc<Mutex<Held>> = Arc::default();
    // Its values (value commands): `put`, `step`, `start`, `stop`, `axis`.
    let values: Arc<Mutex<Values>> = Arc::default();
    let list = list_file().value_commands;
    // The user's own values its game doesn't know, to say.
    let unknown: Arc<Mutex<Vec<String>>> = Arc::default();
    // Its commands of the user's: the keys SideStick mapped to [`FAKE_COMMAND`].
    let mut maps: Vec<(String, &'static str)> = Vec::new();
    let watches: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    std::thread::spawn({
        let watches = Arc::clone(&watches);
        let lights = Arc::clone(&lights);
        let throttle = Arc::clone(&throttle);
        let held = Arc::clone(&held);
        let values = Arc::clone(&values);
        let list = list.clone();
        let unknown = Arc::clone(&unknown);
        move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                let mut v = values
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(answer) = v.take_own(&line) {
                    unknown
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .extend(answer);
                    continue;
                }
                if v.take(&line, &list) {
                    continue;
                }
                drop(v);
                if take_held(
                    &line,
                    &maps,
                    &mut held
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                ) {
                    continue;
                }
                let mut watched = watches
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if take_map(&line, &mut maps, &mut watched) {
                    continue;
                }
                if let Some(key) = line.strip_prefix("forget ") {
                    maps.retain(|(k, _)| k != key.trim());
                }
                if take_send(&line)
                    .is_some_and(|k| maps.iter().any(|(m, n)| m == k && *n == FAKE_COMMAND))
                {
                    lights.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
                    continue;
                }
                drop(watched);
                if take_send(&line) == Some("lights_toggle") {
                    lights.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
                    continue;
                }
                if let Some((key, value)) = take_axis(&line) {
                    if key == "throttle" {
                        *throttle
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(value);
                    }
                    continue;
                }
                take_ask(
                    &line,
                    &mut watches
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                );
            }
            std::process::exit(0);
        }
    });
    let mut typed_said = BTreeMap::new();
    let start = Instant::now();
    let mut out = std::io::stdout().lock();
    let mut say = |line: &str| {
        if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
            // Nobody reads us any more.
            std::process::exit(0);
        }
    };
    let mut since_hello = Instant::now();
    let mut sent = Sent::default();
    let mut closed_at: Option<Instant> = None;
    let mut closed_once = false;
    let mut last_beat = Instant::now();
    let mut trimmed = Instant::now();
    loop {
        let s = start.elapsed().as_secs();
        if script.die_after.is_some_and(|d| s >= d) {
            // A crash: no word, the pipe closes with us.
            std::process::exit(1);
        }
        match closed_at {
            None if !closed_once && script.close_after.is_some_and(|c| s >= c) => {
                say("closed");
                closed_at = Some(Instant::now());
                closed_once = true;
            }
            Some(at) if at.elapsed() >= Duration::from_secs(5) => {
                // The game started again: its list again.
                closed_at = None;
                sent = Sent::default();
                typed_said.clear();
                since_hello = Instant::now();
            }
            _ => {}
        }
        if closed_at.is_none() {
            let first = !sent.listed;
            let mut now_held = *held
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for line in script_lines(
                since_hello.elapsed(),
                &mut sent,
                script.wire,
                lights.load(std::sync::atomic::Ordering::Relaxed) || now_held.typed,
            ) {
                say(&line);
            }
            // "While held": the trim climbs at the game's rate, never while the game is quiet.
            if now_held.trim_up && !sent.loading {
                while trimmed.elapsed() >= TRIM_EVERY {
                    trimmed += TRIM_EVERY;
                    now_held.trim = (now_held.trim + 1.0).min(100.0);
                }
                held.lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .trim = now_held.trim;
            } else {
                trimmed = Instant::now();
            }
            if !sent.loading {
                for line in held_lines(&mut sent, &now_held) {
                    say(&line);
                }
            }
            let now = *throttle
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !sent.loading
                && let Some(line) = throttle_lines(&mut sent, now)
            {
                say(&line);
            }
            let mut v = values
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            v.quiet = sent.loading;
            for line in v.lines(&list, first) {
                say(&line);
            }
            let own = |name: &str| v.own_now(name);
            let asked = watches
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            let typed = typed_lines(since_hello.elapsed(), &asked, &mut typed_said, own);
            drop(v);
            let refused = std::mem::take(
                &mut *unknown
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner),
            );
            for line in typed.iter().chain(&refused) {
                say(line);
            }
            if last_beat.elapsed() >= BEAT {
                last_beat = Instant::now();
                say("beat");
            }
        }
        std::thread::sleep(TICK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its values: set, stepped (dropped while it loads), held with a number that can change, back to its axis or its rest.
    #[test]
    fn the_fake_plays_its_values() {
        let list = list_file().value_commands;
        let mut v = Values::default();
        assert_eq!(v.lines(&list, true).len(), 6, "every one at the start");
        let mut play = |line: &str, quiet: bool| {
            v.quiet = quiet;
            assert!(v.take(line, &list), "{line}");
            v.lines(&list, false).join(", ")
        };
        assert_eq!(play("put flaps 33", true), "set flaps-now 33");
        assert_eq!(play("step heading -5 wrap", false), "set heading-now 355");
        assert_eq!(play("step heading 5", true), "", "loading: dropped");
        assert_eq!(
            play("step aileron-trim 0.2", false),
            "set aileron-trim-now 0.2"
        );
        assert_eq!(play("start brake 60", false), "set brake-now 60");
        assert_eq!(play("start brake 100", false), "set brake-now 100");
        assert_eq!(play("put brake 20", false), "", "held: it wins");
        assert_eq!(play("stop brake", false), "set brake-now 0", "its rest");
        assert_eq!(play("axis brake 0.00000", false), "set brake-now 50");
        play("start brake 100", false);
        assert_eq!(play("axis brake -0.50000", false), "");
        assert_eq!(play("stop brake", false), "set brake-now 25", "its axis");
        for other in [
            "send lights_toggle",
            "start boost",
            "axis throttle 1",
            "beat",
        ] {
            assert!(!v.take(other, &list), "{other}");
        }
    }

    /// Held commands (format 8): `start` and `stop` held, a mapped command of the user's too; said back when they change.
    #[test]
    fn the_fake_holds_what_sidestick_starts() {
        let maps = vec![
            ("typed-4".to_string(), FAKE_COMMAND),
            ("typed-7".to_string(), FAKE_TRIM),
        ];
        let mut held = Held::default();
        assert!(take_held("start boost", &maps, &mut held));
        assert!(take_held("start typed-4", &maps, &mut held));
        assert!(take_held("start typed-7", &maps, &mut held) && held.trim_up);
        assert!(take_held("stop typed-7", &maps, &mut held));
        assert!(!take_held("send boost", &maps, &mut held));
        assert!(held.boost && held.typed && !held.trim_up);
        let mut sent = Sent::default();
        held.trim = 3.0;
        assert_eq!(
            held_lines(&mut sent, &held),
            ["set boost on", "set trim-now 3.0"]
        );
        assert!(held_lines(&mut sent, &held).is_empty(), "said once");
        assert!(take_held("stop boost", &maps, &mut held));
        assert_eq!(held_lines(&mut sent, &held), ["set boost off"]);
    }
    use sidestick_core::game::link::{Feed, GameLink};

    /// The `needs` script: no file "can't find" (3), its file there runs, `wont-load` refuses it (4).
    #[test]
    fn the_needs_script_ends_with_its_codes() {
        assert_eq!(needs_exit(false, false, false), None);
        assert_eq!(needs_exit(true, false, false), Some(3));
        assert_eq!(needs_exit(true, false, true), None);
        assert_eq!(needs_exit(true, true, false), Some(3));
        assert_eq!(needs_exit(true, true, true), Some(4));
        let s = Script::from_words("wont-load");
        assert!(s.needs && s.wont_load);
        assert_eq!(s.args(), ["--needs-file", "--wont-load"]);
    }

    /// A command of the user's: the fake's own name kept (any case), another left to `watches`, where it's unknown.
    #[test]
    fn the_fake_takes_its_one_command() {
        let (mut maps, mut watches) = (Vec::new(), Vec::new());
        assert!(take_map(
            "map typed-4 fake_lights_toggle",
            &mut maps,
            &mut watches
        ));
        assert!(take_map("map typed-5 GEAR_TOGGLE", &mut maps, &mut watches));
        assert!(!take_map(
            "watch typed-6 L:X|number",
            &mut maps,
            &mut watches
        ));
        assert_eq!(maps, [("typed-4".to_string(), FAKE_COMMAND)]);
        assert_eq!(
            watches,
            [("typed-5".to_string(), "GEAR_TOGGLE".to_string())]
        );
        let mut said = BTreeMap::new();
        assert_eq!(
            typed_lines(Duration::ZERO, &watches, &mut said, |_| None),
            ["unknown typed-5"]
        );
        assert!(list_file().typed_commands);
    }

    /// Output to the game: `send lights_toggle` read, the lights said when they change; its list file lists three commands,
    /// and its game says at connect it doesn't know one of them.
    #[test]
    fn the_fake_takes_a_command() {
        assert_eq!(take_send("send lights_toggle"), Some("lights_toggle"));
        assert_eq!(take_send("watch typed-1 L:X|number"), None);
        let mut sent = Sent::default();
        let first = script_lines(Duration::ZERO, &mut sent, None, false);
        assert!(first.contains(&"unknown missing".to_string()));
        assert!(first.contains(&"set lights off".to_string()));
        let on = script_lines(Duration::from_millis(100), &mut sent, None, true);
        assert!(on.contains(&"set lights on".to_string()), "{on:?}");
        let keys: Vec<String> = list_file().commands.into_iter().map(|c| c.key).collect();
        assert_eq!(keys, ["lights_toggle", "boost", "trim_up", "missing"]);
    }

    /// Output to the game, its axes: `axis throttle <value>` read, said back as `throttle-now` (0 to 100) when it changes;
    /// its list file lists two axes, the throttle resting at idle.
    #[test]
    fn the_fake_takes_an_axis() {
        assert_eq!(take_axis("axis throttle 0.50000"), Some(("throttle", 0.5)));
        assert_eq!(take_axis("axis throttle x"), None);
        assert_eq!(take_axis("send lights_toggle"), None);
        let mut sent = Sent::default();
        assert_eq!(throttle_lines(&mut sent, None), None, "nothing set yet");
        assert_eq!(
            throttle_lines(&mut sent, Some(0.5)).as_deref(),
            Some("set throttle-now 75.0")
        );
        assert_eq!(
            throttle_lines(&mut sent, Some(0.5)),
            None,
            "the same: nothing"
        );
        let axes: Vec<(String, f64)> = (list_file().axes.into_iter())
            .map(|a| (a.key, a.rest))
            .collect();
        assert_eq!(
            axes,
            [
                ("throttle".to_string(), -1.0),
                ("ailerons".to_string(), 0.0),
                // Its values, a light aside.
                ("flaps".to_string(), -1.0),
                ("brake".to_string(), -1.0),
                ("heading".to_string(), -1.0),
                ("aileron-trim".to_string(), 0.0),
            ]
        );
    }

    /// Every line the script says is one the link takes.
    #[test]
    fn the_script_speaks_the_wire() {
        let mut link = GameLink::default();
        let mut sent = Sent::default();
        let mut game = sidestick_core::game::GameInputs::new(SIGNATURE);
        game.value("hull");
        game.state("gear", "deployed");
        let mut t = Duration::ZERO;
        let mut gear_seen = 0;
        while t < Duration::from_secs(70) {
            for line in script_lines(t, &mut sent, None, false) {
                link.line(&line, t)
                    .unwrap_or_else(|e| panic!("{line}: {e:?}"));
            }
            link.line("beat", t).unwrap();
            let mut out = sidestick_core::eval::InputState::new();
            assert_eq!(link.feed(&game, game.controls(), t, &mut out), Feed::Live);
            if out
                .values()
                .any(|v| *v == sidestick_core::input::InputValue::Button(true))
            {
                gear_seen += 1;
            }
            t += TICK;
        }
        assert!(gear_seen > 0, "the gear deployed at times");
        assert_eq!(link.take_counts().1, 0);
    }

    /// Its list file says what its script declares on the wire.
    #[test]
    fn its_list_file_is_what_it_declares() {
        let mut link = GameLink::default();
        for line in script_lines(Duration::ZERO, &mut Sent::default(), None, false) {
            link.line(&line, Duration::ZERO).unwrap();
        }
        let (mut values, mut states, mut numbers) = link.declared();
        values.sort_unstable();
        numbers.sort_unstable();
        let file = list_file();
        let mut file_numbers: Vec<(&str, &str)> = (file.numbers.iter())
            .map(|n| (n.key.as_str(), n.unit.as_str()))
            .collect();
        file_numbers.sort_unstable();
        assert_eq!(numbers, file_numbers);
        states.sort_unstable();
        let file = list_file();
        let mut file_values: Vec<&str> = file.values.iter().map(|v| v.key.as_str()).collect();
        file_values.sort_unstable();
        assert_eq!(values, file_values);
        let mut file_states: Vec<(&str, &[String])> = (file.states.iter())
            .map(|s| (s.key.as_str(), s.values.as_slice()))
            .collect();
        file_states.sort_unstable();
        assert_eq!(states, file_states);
    }

    /// The fake game's names of the user's ("Type a name"): asked on its stdin as SideStick asks, each change said, an
    /// unknown one once, every line taken by the link; the lever moving reads as none of its values.
    #[test]
    fn the_fake_reads_names_of_the_users() {
        use sidestick_core::game::typed::{TypedKind, TypedName, TypedValue};
        let lever = TypedName::new(
            "L:FAKE_LEVER",
            None,
            TypedKind::Values(
                [(0.0, "Up"), (1.0, "Off"), (2.0, "Down")]
                    .map(|(at, is)| TypedValue { at, is: is.into() })
                    .to_vec(),
            ),
        );
        let names = [lever, TypedName::new("L:NOPE", None, TypedKind::Plain)];
        let mut link = GameLink::default();
        let mut watches = Vec::new();
        for line in link.sync(&names) {
            take_ask(&line, &mut watches);
        }
        assert_eq!(watches.len(), 2);
        let mut game = sidestick_core::game::GameInputs::new(SIGNATURE);
        game.add_typed(&names[0], true);
        let mut sent = Sent::default();
        let mut said = BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut t = Duration::ZERO;
        while t < Duration::from_secs(13) {
            let lines = script_lines(t, &mut sent, None, false);
            for line in lines
                .iter()
                .chain(&typed_lines(t, &watches, &mut said, |_| None))
            {
                link.line(line, t)
                    .unwrap_or_else(|e| panic!("{line}: {e:?}"));
            }
            link.line("beat", t).unwrap();
            let mut out = sidestick_core::eval::InputState::new();
            link.feed(&game, game.controls(), t, &mut out);
            let on: Vec<&str> = (game.inputs())
                .filter(|(i, _)| {
                    out.get(i) == Some(&sidestick_core::input::InputValue::Button(true))
                })
                .filter_map(|(_, n)| match n {
                    sidestick_core::game::GameInput::State { is, .. } => Some(is),
                    _ => None,
                })
                .collect();
            seen.insert(on.join(","));
            t += TICK;
        }
        assert_eq!(
            seen,
            ["", "Down", "Off", "Up"].map(String::from).into(),
            "none while it moves"
        );
        assert_eq!(link.unknown(), ["L:NOPE"]);
        take_ask("forget typed-2", &mut watches);
        assert_eq!(watches.len(), 1);
        // The form's name, tried before it's saved: a `Z:` name the fake can't check reads 0, never orange.
        let z = TypedName::new("Z:ANY", None, TypedKind::Plain);
        for line in link.try_name(Some(&z)) {
            take_ask(&line, &mut watches);
        }
        for line in typed_lines(t, &watches, &mut said, |_| None) {
            link.line(&line, t).unwrap();
        }
        assert_eq!(
            link.trial(),
            Some((
                "Z:ANY",
                None,
                sidestick_core::game::link::TrialNow::Reading(0.0)
            ))
        );
        assert!(
            sidestick_core::game::addon::AddonFile::parse(LIST_FILE)
                .unwrap()
                .typed_form
                .unchecked("Z:ANY")
        );
    }

    #[test]
    fn the_script_reads_from_its_words() {
        let s = Script::from_words("close-after=30 die-after=60 other");
        assert_eq!(s.close_after, Some(30));
        assert_eq!(s.die_after, Some(60));
        assert_eq!(s.args(), ["--close-after", "30", "--die-after", "60"]);
        assert_eq!(Script::from_words(""), Script::default());
    }
}
