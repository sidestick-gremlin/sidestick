//! Writing a profile or preset back as a file.

use crate::axis::{AxisRange, AxisSetup, Curve, Smoothing};
use crate::button::{ButtonSetup, Press, PulseOn};
use crate::condition::{Conditions, Gone, Reads, Test};
use crate::config::{PROFILE_FORMAT, axis_name, file_time, float, string};
use crate::game::GameInput;
use crate::input::{Control, InputRef};
use crate::times::Period;

use crate::led::LedState;
use crate::macros::{Flat, RepeatStop, Target};
use crate::preset::Preset;
use crate::profile::{
    Action, ActionKind, AxisTarget, LedLine, LedTarget, MergeHow, ModeId, Profile, Switch,
    merge_of, zone_of,
};

use super::ids::{Kind, id_text};

/// An LED action's or a mode color's target: `device = "…", led = "onboard:3"` or `group = "g3"`.
fn led_target_fields(target: &LedTarget) -> String {
    match target {
        LedTarget::Led(l) => format!("device = \"{}\", led = \"{}\"", l.device, l.led),
        LedTarget::Group { device, id } => format!(
            "device = \"{}\", group = {}",
            device.0,
            string(&id_text(Kind::Group, *id))
        ),
        LedTarget::All => "all = true".to_string(),
        LedTarget::ThisKey(part) => match part.word() {
            None => "this_key = true".to_string(),
            Some(part) => format!("this_key = \"{part}\""),
        },
    }
}

/// A mode by its ID in a file: `"m2"`, `"m0"` for the default mode.
fn mode_ref(profile: &Profile, mode: ModeId) -> String {
    string(&id_text(Kind::Mode, profile.mode_id(mode)))
}

/// A link to a preset (DESIGN.md "Identity and names", "Presets by ID"): `{ id = "…", name = "Soft stick" }`, the
/// name for a reader; a link that never found its preset has no ID yet: its name alone, as it was read.
fn link(l: &crate::preset_store::PresetLink) -> String {
    match l.id {
        Some(id) => format!("{{ id = \"{id}\", name = {} }}", string(&l.name)),
        None => string(&l.name),
    }
}

/// A preset file's head: `[kind]`, its `id` (left out while it has none: the store gives it one at load) and its name.
fn preset_head(kind: &str, id: crate::preset_store::PresetId, name: &str) -> String {
    let mut out = format!("format = {PROFILE_FORMAT}\n\n[{kind}]\n");
    if !id.is_nil() {
        out += &format!("id = \"{id}\"\n");
    }
    out + &format!("name = {}\n", string(name))
}

pub fn write_preset(preset: &Preset) -> String {
    let mut out = preset_head("preset", preset.id, &preset.name);
    write_axis_setup(&mut out, &preset.setup);
    out
}

/// The profile as a file, in the same layout as `docs/examples/profile.toml` (without its comments).
/// Default settings are left out, so a generated profile stays as short as a hand-written one.
pub fn write_profile(profile: &Profile) -> String {
    let mut out = format!(
        "format = {PROFILE_FORMAT}\n\n[profile]\nname = {}\n",
        string(&profile.name)
    );
    if !profile.executables.is_empty() {
        let patterns: Vec<String> = profile.executables.iter().map(|e| string(e)).collect();
        out += &format!("executables = [{}]\n", patterns.join(", "));
    }
    if profile.start_mode != ModeId::DEFAULT {
        out += &format!("start_mode = {}\n", mode_ref(profile, profile.start_mode));
    }
    if profile.next_id > 1 {
        out += &format!("next_id = {}\n", profile.next_id);
    }
    // The devices whose LED groups are this profile's own copy (the others use the device's).
    if !profile.own_led_groups.is_empty() {
        let own: Vec<String> = profile
            .own_led_groups
            .iter()
            .map(|d| format!("\"{}\"", d.0))
            .collect();
        out += &format!("own_led_groups = [{}]\n", own.join(", "));
    }
    write_mode_leds(&mut out, profile, ModeId::DEFAULT);
    for d in profile.device_list.iter().filter(|d| !d.id.is_game()) {
        out += &format!("\n[[device]]\nid = \"{}\"\n", d.id.0);
        if d.optional {
            out += "optional = true\n";
        }
        if d.mapped_by_hand {
            out += "mapped_by_hand = true\n";
        }
    }
    // The add-ons it lists, by their signature (`[[game]]`).
    for d in profile.device_list.iter().filter(|d| d.id.is_game()) {
        let Some(game) = profile.games.iter().find(|g| g.device == d.id) else {
            continue;
        };
        out += &format!("\n[[game]]\nname = {}\n", string(&game.signature));
        if d.optional {
            out += "optional = true\n";
        }
    }
    // The names of the user's it reads, carried for another PC ("Type a name", point 5).
    let reads = profile.game_reads();
    for game in &profile.games {
        let read: Vec<&str> = (reads.iter().filter(|i| i.device == game.device))
            .filter_map(|i| match game.name_of(i.control)? {
                crate::game::GameInput::Value(n) | crate::game::GameInput::Number(n) => Some(n),
                crate::game::GameInput::State { state, .. } => Some(state),
            })
            .collect();
        for t in game
            .typed
            .iter()
            // What it reads, and the commands of the user's it sends (`name = …`): another PC's "Add it" needs both.
            .filter(|t| match t.def.kind.is_command() {
                // One of the user's values goes as a value only, below.
                true => game.own(&t.def.name).is_none() && profile.carries_command(game, &t.def),
                false => read.contains(&t.def.name.as_str()),
            })
        {
            crate::config::typed::write(&mut out, "typed", Some(&game.signature), &t.def);
        }
        // The values of the user's own it uses: its copy says their numbers are raw (IDEAS.md "The user's own values").
        for v in profile.own_used(game) {
            crate::config::own::write(&mut out, "value", Some(&game.signature), &v.carried());
        }
    }
    for (i, mode) in profile.modes.iter().enumerate() {
        out += &format!(
            "\n[[mode]]\nid = {}\nname = {}\n",
            string(&id_text(Kind::Mode, mode.id)),
            string(&mode.name)
        );
        if mode.parent != ModeId::DEFAULT {
            out += &format!("parent = {}\n", mode_ref(profile, mode.parent));
        }
        if let Some(color) = mode.color {
            out += &format!("color = {}\n", string(&color.to_string()));
        }
        write_mode_leds(&mut out, profile, ModeId(i + 1));
    }
    // The game states' configs (IDEAS.md "The game state layer"), in their order: their priority.
    for (i, g) in profile.game_states.iter().enumerate() {
        out += &format!(
            "\n[[game_state]]\nid = {}\nname = {}\n",
            string(&id_text(Kind::Mode, g.mode.id)),
            string(&g.mode.name)
        );
        if let Some(color) = g.mode.color {
            out += &format!("color = {}\n", string(&color.to_string()));
        }
        if !g.used_for.is_empty() {
            out += "used_for = [\n";
            for row in &g.used_for {
                out += &format!("    {{ {} }},\n", used_for_row(row, profile));
            }
            out += "]\n";
        }
        write_mode_leds(&mut out, profile, ModeId::game_state(i));
    }
    for s in &profile.led_sequences {
        out += &format!(
            "\n[[led_sequence]]\nname = {}\nsteps = [\n",
            string(&s.name)
        );
        for step in &s.steps {
            let length = step
                .length
                .map_or(String::new(), |l| format!(", ms = {}", l.as_millis()));
            out += &format!("  {{ {}{length} }},\n", show_fields(&step.show));
        }
        out += "]\n";
    }
    // The profile's own copies of devices' groups (the device's own groups are the bindings').
    for g in profile.led_groups.iter().filter(|g| !g.mounted) {
        let leds: Vec<String> = g.leds.iter().map(|l| format!("\"{l}\"")).collect();
        out += &format!(
            "\n[[led_group]]\nid = {}\nname = {}\ndevice = \"{}\"\nleds = [{}]\n",
            string(&id_text(Kind::Group, g.id)),
            string(&g.name),
            g.device,
            leds.join(", ")
        );
        if let Some(origin) = g.origin {
            out += &format!("copied_from = {}\n", string(&id_text(Kind::Group, origin)));
        }
    }
    for m in &profile.merges {
        let how = match m.how {
            MergeHow::Max => "max",
            MergeHow::CenterSplit => "center-split",
        };
        out += &format!(
            "\n[[merge]]\nid = {}\nname = {}\nfrom = [{{ {} }}, {{ {} }}]\nhow = \"{how}\"\n",
            string(&id_text(Kind::Merge, m.id)),
            string(&m.name),
            input_fields(m.from[0], profile),
            input_fields(m.from[1], profile)
        );
        if m.one_sided {
            out += "range = \"one-sided\"\n";
        }
        out += &mode_switches(&m.modes, profile);
    }
    for a in &profile.stepped {
        out += &format!(
            "\n[[stepped_axis]]\nid = {}\nname = {}\nup = {{ {} }}\ndown = {{ {} }}\n",
            string(&id_text(Kind::Stepped, a.id)),
            string(&a.name),
            input_fields(a.up, profile),
            input_fields(a.down, profile)
        );
        if let Some(reset) = a.reset {
            out += &format!("reset = {{ {} }}\n", input_fields(reset, profile));
        }
        out += &format!("clicks = {}\n", a.clicks);
        out += &mode_switches(&a.modes, profile);
    }
    // Only the linked ones: one no action links goes (DESIGN.md).
    for s in (profile.shared.iter()).filter(|s| !profile.linked_to(s.id).is_empty()) {
        out += &format!(
            "\n[[shared_condition]]\nid = {}\n",
            string(&id_text(Kind::Shared, s.id))
        );
        if let Some(p) = &s.preset {
            out += &format!("preset = {}\n", link(p));
        }
        write_conditions(&mut out, &s.when, profile);
    }
    for stack in &profile.stacks {
        out += &format!(
            "\n[[stack]]\nfrom = {{ {} }}\n",
            input_fields(stack.input, profile)
        );
        if stack.mode != ModeId::DEFAULT {
            out += &format!("mode = {}\n", mode_ref(profile, stack.mode));
        }
        write_conditions(&mut out, &stack.when, profile);
        for action in &stack.actions {
            out += "\n[[stack.action]]\n";
            write_action(&mut out, action, profile);
        }
    }
    out
}

/// A mode's LED colors, `leds = [ … ]` (the default mode's in `[profile]`).
fn write_mode_leds(out: &mut String, profile: &Profile, mode: ModeId) {
    let leds: Vec<_> = profile
        .mode_leds
        .iter()
        .filter(|m| m.mode == mode)
        .collect();
    if leds.is_empty() {
        return;
    }
    *out += "leds = [\n";
    for m in leds {
        *out += &format!(
            "  {{ {}, {} }},\n",
            led_target_fields(&m.target),
            show_fields(&m.show)
        );
    }
    *out += "]\n";
}

/// What an LED shows, as fields: `color = "red"`, with `blink_ms` (and `blink_off`) when it blinks, or
/// `sequence = "Gear down"`.
fn show_fields(show: &LedState) -> String {
    match show {
        LedState::Solid(c) => format!("color = \"{c}\""),
        LedState::Blink {
            color,
            period,
            between,
        } => format!(
            "color = \"{color}\", {}{}",
            blink_text(*period),
            between.map_or(String::new(), |c| format!(", blink_off = \"{c}\""))
        ),
        LedState::Sequence(s) => format!("sequence = {}", string(&s.name)),
    }
}

/// `blink = "slow"`, this PC's, or its own `blink_ms = 700`.
fn blink_text(period: Period) -> String {
    match period {
        Period::Slow => "blink = \"slow\"".into(),
        Period::Fast => "blink = \"fast\"".into(),
        Period::Own(d) => format!("blink_ms = {}", d.as_millis()),
    }
}

fn write_action(out: &mut String, action: &Action, profile: &Profile) {
    match &action.kind {
        ActionKind::Zone(zone) => {
            let (id, name) = profile
                .zones
                .get(zone.zone)
                .map_or((String::from("?"), "?"), |z| {
                    (id_text(Kind::Zone, z.id), z.name.as_str())
                });
            if let Some(n) = zone.number {
                let unit = (profile.zones.get(zone.zone)).and_then(|z| z.unit.as_deref());
                let mut parts = vec![
                    format!("id = {}", string(&id)),
                    format!("name = {}", string(name)),
                ];
                if let Some(low) = n.low {
                    parts.push(format!("at_least = {}", number(low)));
                }
                if let Some(high) = n.high {
                    parts.push(format!("at_most = {}", number(high)));
                }
                parts.push(format!("unit = {}", string(unit.unwrap_or("?"))));
                if let Some(m) = n.margin {
                    parts.push(format!("margin = {}", number(m)));
                }
                *out += &format!("zone = {{ {} }}\n", parts.join(", "));
            } else {
                *out += &format!(
                    "zone = {{ id = {}, name = {}, in = [{}, {}]{} }}\n",
                    string(&id),
                    string(name),
                    percent(zone.low),
                    percent(zone.high),
                    if zone.one_sided {
                        ", range = \"one-sided\""
                    } else {
                        ""
                    }
                );
            }
        }
        ActionKind::Switch(switch) => {
            let name = |m: &ModeId| mode_ref(profile, *m);
            *out += &match switch {
                Switch::Hard(m) => format!("switch = {{ hard = {} }}\n", name(m)),
                Switch::Temporary(m) => format!("switch = {{ temporary = {} }}\n", name(m)),
                Switch::Toggle(m) => format!("switch = {{ toggle = {} }}\n", name(m)),
                Switch::Parent => "switch = \"parent\"\n".to_string(),
            };
        }
        ActionKind::Axis { setup, target } => {
            *out += &format!("to = {{ {} }}\n", axis_target_fields(target));
            if let Some((low, high)) = action.part {
                *out += &format!("part = [{}, {}]\n", percent(low), percent(high));
            }
            match &action.preset {
                Some(l) => *out += &format!("preset = {}\n", link(l)),
                None => write_axis_setup(out, setup),
            }
            if let Some(name) = &action.was_preset {
                *out += &format!("was_preset = {}\n", string(name));
            }
        }
        ActionKind::Saturation(s) => {
            *out += &format!("saturation = {{ {} }}\n", axis_target_fields(&s.target));
            *out += &match &s.preset {
                Some(l) => format!("saturation_preset = {}\n", link(l)),
                // Detached from a preset that was missing: the least there is.
                None => format!("max = {}\n", s.max.max(*crate::saturation::MAX.start())),
            };
            if let Some(by) = s.by {
                *out += &format!("by = {{ {} }}\n", input_fields(by, profile));
            }
            if let Some(name) = &s.was_preset {
                *out += &format!("was_preset = {}\n", string(name));
            }
            if let Some(s) = &s.screen {
                write_screen(out, s, true);
            }
        }
        ActionKind::Trim(t) => {
            *out += &format!(
                "trim = {{ {} }}\nmax = {}\n",
                axis_target_fields(&t.target),
                t.max
            );
            if let Some(by) = t.by {
                *out += &format!("by = {{ {} }}\n", input_fields(by, profile));
            }
            if t.invert {
                *out += "invert = true\n";
            }
            if let Some(s) = &t.screen {
                write_screen(out, s, true);
            }
        }
        ActionKind::Button { setup, target } => {
            *out += &format!(
                "to = {{ vjoy = {}, button = {} }}\n",
                target.device.0, target.button
            );
            write_button_setup(out, setup);
        }
        ActionKind::Key { setup, keys } => {
            *out += &format!("to = {{ key = {} }}\n", string(&keys.to_string()));
            write_button_setup(out, setup);
        }
        ActionKind::Mouse { setup, button } => {
            *out += &format!("to = {{ mouse = \"{}\" }}\n", button.name());
            write_button_setup(out, setup);
        }
        ActionKind::Game {
            setup,
            command,
            act,
        } => {
            *out += &format!("to = {{ {} }}\n", command_fields(command, *act));
            let send = act.send_on();
            if send != crate::game::command::SendOn::On {
                *out += &format!("send = \"{}\"\n", send.word());
            }
            write_button_setup(out, setup);
        }
        ActionKind::Macro {
            steps,
            repeat,
            preset,
            was_preset,
        } => {
            // Linked: the link only, its steps are the preset's (mounted at load).
            match preset {
                Some(l) => *out += &format!("macro_preset = {}\n", link(l)),
                None => {
                    write_macro_steps(out, steps);
                    if let Some(name) = was_preset {
                        *out += &format!("was_preset = {}\n", string(name));
                    }
                }
            }
            if let Some(r) = repeat {
                *out += &format!("repeat_ms = {}\n", file_time::text(r.every));
                match r.stop {
                    RepeatStop::Toggle => {}
                    RepeatStop::Held => *out += "repeat = \"held\"\n",
                    RepeatStop::Runs(n) => *out += &format!("repeat = {n}\n"),
                }
            }
        }
        ActionKind::Cycle { rows } => write_cycle_rows(out, rows, profile),
        ActionKind::Brightness { turn } => *out += &format!("brightness = \"{}\"\n", turn.word()),
        ActionKind::SetAxis(s) => *out += &format!("{}\n", set_axis_text(s, profile)),
        ActionKind::Screen(s) => write_screen(out, s, false),
        ActionKind::Hat { target } => {
            *out += &format!(
                "to = {{ vjoy = {}, hat = {} }}\n",
                target.device.0, target.hat
            );
        }
        ActionKind::Led {
            setup,
            lines,
            off,
            preset,
            was_preset,
            on_press,
        } => match preset {
            // Linked: the link only, its lists, toggle and "On each press" are the preset's (mounted at load).
            Some(l) => {
                *out += &format!("led_preset = {}\n", link(l));
                let mut own = *setup;
                own.toggle = false;
                write_button_setup(out, &own);
            }
            None => {
                write_led_action(out, lines, off);
                if let Some(name) = was_preset {
                    *out += &format!("was_preset = {}\n", string(name));
                }
                if *on_press && !setup.toggle {
                    *out += "on_press = true\n";
                }
                write_button_setup(out, setup);
            }
        },
    }
    let (name, threshold) = match action.press {
        Press::Any => ("", None),
        Press::Short(t) => ("short", t),
        Press::Long(t) => ("long", t),
    };
    if !name.is_empty() {
        *out += &format!("press = \"{name}\"\n");
        if let Some(own) = threshold {
            *out += &format!("press_ms = {}\n", own.as_millis());
        }
    }
    if !action.enabled {
        *out += "enabled = false\n";
    }
    match action.shared {
        // The link only: its list is the shared condition's, written once.
        Some(id) => {
            *out += &format!(
                "shared_condition = {}\n",
                string(&id_text(Kind::Shared, id))
            )
        }
        None => write_conditions(out, &action.when, profile),
    }
}

/// `screen = { on = { device = "…", button = 12 }, value = "output", name = "Trim" }`: only what isn't a new one's. `built_in`: a
/// saturation's or a trim's, which shows its amount, no `value` to say.
fn write_screen(out: &mut String, s: &crate::screen::Screen, built_in: bool) {
    use crate::screen::{ScreenId, Shows, Turned, ValueLook};
    let mut parts = Vec::new();
    if let Some(on) = s.on {
        let screen = match on.screen {
            ScreenId::Button(n) => format!("button = {n}"),
            ScreenId::Strip(side, third) => {
                format!("strip = \"{}\", part = \"{}\"", side.word(), third.word())
            }
        };
        parts.push(format!("on = {{ device = \"{}\", {screen} }}", on.device));
    }
    match &s.shows {
        Shows::Text(t) => parts.push(format!("text = {}", string(t))),
        Shows::Icon { icon, name } => {
            parts.push(format!("icon = \"{icon}\", text = {}", string(name)))
        }
        Shows::Picture { picture, name, .. } => {
            parts.push(format!("picture = \"{picture}\", text = {}", string(name)))
        }
        Shows::Value {
            name,
            raw,
            decimals,
            look,
            ends,
        } => {
            let value = if *raw { "input" } else { "output" };
            if !built_in {
                parts.push(format!("value = \"{value}\""));
            }
            if !name.is_empty() {
                parts.push(format!("name = {}", string(name)));
            }
            if *decimals > 0 {
                parts.push(format!("decimals = {decimals}"));
            }
            if *look != ValueLook::Number {
                parts.push(format!("look = \"{}\"", look.word()));
            }
            if let ValueLook::Dial(turned) = look
                && *turned != Turned::Up
            {
                parts.push(format!("turned = \"{}\"", turned.word()));
            }
            for (word, end) in [("from", ends.from), ("to", ends.to)] {
                parts.extend(end.map(|v| format!("{word} = {v}")));
            }
        }
    }
    // Linked: the link only, its lists are the preset's (mounted at load).
    let own = |lines: &[LedLine]| {
        let lines: Vec<String> = lines.iter().map(led_line).collect();
        (s.light.preset.is_none() && !lines.is_empty())
            .then(|| format!("leds = [{}]", lines.join(", ")))
    };
    parts.extend(own(&s.light.off));
    if let Some(text) = &s.again {
        let mut again = vec![format!("text = {}", string(text))];
        if let Shows::Picture {
            second: Some(p), ..
        } = &s.shows
        {
            again.insert(0, format!("picture = \"{p}\""));
        }
        again.extend(own(&s.light.lines));
        parts.push(format!("again = {{ {} }}", again.join(", ")));
    }
    if let Some(l) = &s.light.preset {
        parts.push(format!("led_preset = {}", link(l)));
    }
    if let Some(name) = &s.light.was_preset {
        parts.push(format!("was_preset = {}", string(name)));
    }
    if let Some(c) = s.background {
        parts.push(format!("background = \"{c}\""));
    }
    if let Some(own) = s.stays {
        parts.push(format!("stays_ms = {}", own.as_millis()));
    }
    *out += &format!("screen = {{ {} }}\n", parts.join(", "));
}

/// A macro step's target, as fields: `key = "G"`, `vjoy = 1, button = 3`, …
fn target_fields(target: &Target) -> String {
    match target {
        Target::Key(k) => format!("key = {}", string(&k.to_string())),
        Target::Mouse(b) => format!("mouse = \"{}\"", b.name()),
        Target::VJoy(b) => format!("vjoy = {}, button = {}", b.device.0, b.button),
        Target::Device(input) => format!(
            "device = \"{}\", {}",
            input.device,
            control_field(input.control)
        ),
        Target::Game(c, act) => command_fields(c, (*act).into()),
    }
}

/// A game command and what it does, as fields: `game = "msfs", name = "FLAPS_SET", set = 33`.
fn command_fields(c: &crate::game::command::GameCommand, act: crate::game::value::Act) -> String {
    use crate::game::value::{Act, HoldAt};
    let does = match act {
        Act::Send(_) => String::new(),
        Act::Set { to, .. } => format!(", set = {to}"),
        Act::Hold(HoldAt { at, then: None }) => format!(", hold = {at}"),
        Act::Hold(HoldAt {
            at,
            then: Some(then),
        }) => format!(", hold = {at}, then = {then}"),
        Act::Step { by, wrap: false } => format!(", step = {by}"),
        Act::Step { by, wrap: true } => format!(", step = {by}, wrap = true"),
    };
    format!(
        "game = {}, {} = {}{does}",
        string(&c.game),
        if c.typed { "name" } else { "command" },
        string(&c.name)
    )
}

/// A button action's setup lines (vJoy button, key or mouse), leaving out what's at its default.
fn write_button_setup(out: &mut String, setup: &ButtonSetup) {
    if setup.invert {
        *out += "invert = true\n";
    }
    if let Some(pulse) = setup.pulse {
        let on = match pulse.on {
            PulseOn::Press => "press",
            PulseOn::Release => "release",
            PulseOn::Both => "both",
        };
        *out += &format!("pulse = \"{on}\"\n");
        if let Some(own) = pulse.length {
            *out += &format!("pulse_ms = {}\n", own.as_millis());
        }
    }
    if setup.toggle {
        *out += "toggle = true\n";
    }
}

/// The axis setup's lines, leaving out what's at its default.
fn write_axis_setup(out: &mut String, setup: &AxisSetup) {
    if setup.range == AxisRange::OneSided {
        *out += "range = \"one-sided\"\n";
    }
    let dz = setup.deadzone;
    let mut parts = Vec::new();
    if dz.low_end() != 0.0 {
        parts.push(format!("low_end = {}", float(dz.low_end())));
    }
    match dz.center() {
        Some(0.0) => {}
        Some(w) => parts.push(format!("center = {}", float(w))),
        None => {
            let (low, high) = dz.center_band();
            parts.push(format!("center = [{}, {}]", float(low), float(high)));
        }
    }
    if dz.high_end() != 0.0 {
        parts.push(format!("high_end = {}", float(dz.high_end())));
    }
    if !parts.is_empty() {
        *out += &format!("deadzone = {{ {} }}\n", parts.join(", "));
    }
    match &setup.curve_low {
        Some(low) => {
            *out += &format!(
                "curve = {{ low = {}, high = {} }}\n",
                curve_text(low),
                curve_text(&setup.curve)
            )
        }
        None if setup.curve != Curve::Linear => {
            *out += &format!("curve = {}\n", curve_text(&setup.curve))
        }
        None => {}
    }
    if setup.invert {
        *out += "invert = true\n";
    }
    let limit = setup.limit;
    if limit.low() == limit.high() {
        if limit.high() != 1.0 {
            *out += &format!("limit = {}\n", float(limit.high()));
        }
    } else {
        *out += &format!(
            "limit = {{ low = {}, high = {} }}\n",
            float(limit.low()),
            float(limit.high())
        );
    }
    if setup.smoothing != Smoothing::Off {
        *out += "smoothing = true\n";
    }
    if let Smoothing::Own(own) = setup.smoothing {
        *out += &format!("smoothing_ms = {}\n", own.as_millis());
    }
}

fn curve_text(curve: &Curve) -> String {
    match curve {
        Curve::Linear => "\"linear\"".into(),
        Curve::Expo(k) => format!("{{ expo = {} }}", float(*k)),
        Curve::Points(spline) => {
            let points: Vec<String> = spline
                .points()
                .map(|(x, y)| format!("[{}, {}]", float(x), float(y)))
                .collect();
            let mut extra = String::new();
            if spline.softness() != 1.0 {
                extra += &format!(", softness = {}", float(spline.softness()));
            }
            if !spline.center_locked() {
                extra += ", lock_center = false";
            }
            format!("{{ points = [{}]{extra} }}", points.join(", "))
        }
    }
}

/// `when = [ … ]` or `when_any = [ … ]`, one condition per line; nothing for no conditions. "A mode is active"
/// conditions aren't in the file format yet (EDGE_CASES C7): they're left out.
fn write_conditions(out: &mut String, when: &Conditions, profile: &Profile) {
    let written: Vec<_> = when
        .list
        .iter()
        .filter(|c| !matches!(c.test, Test::ModeActive(_)))
        .collect();
    if written.is_empty() {
        return;
    }
    *out += if when.any {
        "when_any = [\n"
    } else {
        "when = [\n"
    };
    for c in written {
        let fields = match &c.input {
            Reads::Input(input) => input_fields(*input, profile),
            // Broken (C13): its ID and the name it last had (C14); fixed in the file, or by a zone of that name.
            Reads::Gone(Gone { id, name }) => {
                format!(
                    "zone = {}, was = {}",
                    string(&id_text(Kind::Zone, *id)),
                    string(name)
                )
            }
        };
        let mut line = format!("  {{ {fields}");
        if let Test::Toward(d) = c.test {
            line += &format!(", direction = \"{}\"", d.name());
        }
        if c.not {
            line += ", not = true";
        }
        *out += &format!("{line} }},\n");
    }
    *out += "]\n";
    // Its light (DESIGN.md "A condition's light"), only beside conditions written.
    // Linked to an LED preset: the link only, its lines are the preset's (as an LED action's `led_preset`).
    if let Some(l) = &when.light_preset {
        *out += &format!("light_preset = {}\n", link(l));
    } else if !when.light.is_empty() {
        if let Some(name) = &when.light_was_preset {
            *out += &format!("light_was_preset = {}\n", string(name));
        }
        *out += "light = [\n";
        for line in &when.light {
            *out += &format!("  {},\n", led_line(line));
        }
        *out += "]\n";
    }
}

/// A % for a file: 80 is written 80, not 80.0.
/// A game number in the file (a zone's end, its margin): whole numbers without a point.
fn number(x: f64) -> String {
    percent(crate::travel::Travel(x))
}

fn percent(crate::travel::Travel(p): crate::travel::Travel) -> String {
    if p.fract() == 0.0 {
        format!("{p:.0}")
    } else {
        float(p)
    }
}

/// A config's row (IDEAS.md "The game state layer"): one value in the short form, several as a table of states'
/// values, by state name so the file reads back the same.
/// A one-value table read from a file (`is = { category = "helicopter" }`) is written back in the short form
/// (`state = "category", is = "helicopter"`): the same row, on purpose, so the text isn't byte-stable for that input.
fn used_for_row(row: &[InputRef], profile: &Profile) -> String {
    if let [input] = row {
        return input_fields(*input, profile);
    }
    let mut game = None;
    let mut values: Vec<(&str, &str)> = (row.iter())
        .filter_map(|&i| match profile.game_name(i)? {
            (g, GameInput::State { state, is }) => {
                game = Some(g);
                Some((state, is))
            }
            _ => None,
        })
        .collect();
    values.sort();
    let values: Vec<String> = (values.iter())
        .map(|(state, is)| format!("{} = {}", key(state), string(is)))
        .collect();
    format!(
        "game = {}, is = {{ {} }}",
        string(game.map_or("", |g| g.signature.as_str())),
        values.join(", ")
    )
}

/// A TOML key: bare when it can be, quoted otherwise.
fn key(name: &str) -> String {
    let bare = !name.is_empty()
        && (name.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if bare { name.to_string() } else { string(name) }
}

/// A switch per mode, keyed by the modes' IDs, bare: `modes = { m2 = false }`. Nothing when no mode says.
fn mode_switches(switches: &[(ModeId, bool)], profile: &Profile) -> String {
    if switches.is_empty() {
        return String::new();
    }
    let switches: Vec<String> = (switches.iter())
        .map(|&(mode, on)| format!("{} = {on}", id_text(Kind::Mode, profile.mode_id(mode))))
        .collect();
    format!("modes = {{ {} }}\n", switches.join(", "))
}

/// `zone = "z3"` for a zone, `merge = "mg4"` for a merge, `stepped_axis = "sa5"` (by their IDs), `device = "…", button = 3` for anything else.
fn input_fields(input: InputRef, profile: &Profile) -> String {
    if let Some(m) = merge_of(input).and_then(|m| profile.merges.get(m)) {
        return format!("merge = {}", string(&id_text(Kind::Merge, m.id)));
    }
    if let Some(a) = crate::stepped::stepped_of(input).and_then(|i| profile.stepped.get(i)) {
        return format!("stepped_axis = {}", string(&id_text(Kind::Stepped, a.id)));
    }
    if let Some((game, name)) = profile.game_name(input) {
        let game = string(&game.signature);
        return match name {
            GameInput::Value(v) => format!("game = {game}, value = {}", string(v)),
            GameInput::Number(n) => format!("game = {game}, number = {}", string(n)),
            GameInput::State { state, is } => {
                format!(
                    "game = {game}, state = {}, is = {}",
                    string(state),
                    string(is)
                )
            }
        };
    }
    match zone_of(input).and_then(|z| profile.zones.get(z)) {
        Some(z) => format!("zone = {}", string(&id_text(Kind::Zone, z.id))),
        None => format!(
            "device = \"{}\", {}",
            input.device,
            control_field(input.control)
        ),
    }
}

fn control_field(control: Control) -> String {
    match control {
        Control::Axis(axis) => format!("axis = \"{}\"", axis_name(axis)),
        Control::Button(b) => format!("button = {b}"),
        Control::Hat(h) => format!("hat = {h}"),
        // A game input is written by name (`input_fields`): only one its profile doesn't name lands here, and it
        // reads back as a problem.
        Control::Value(v) => format!("value = {v}"),
        Control::Number(n) => format!("number = {n}"),
        // Counted beside the button, never written.
        Control::Clicks(n) => format!("clicks = {n}"),
    }
}

/// An LED action: one line (and an `off` line on the same targets) in the old, short form, `to = { … }`; anything
/// else as lines (DESIGN.md "The LED canvas", point 16).
fn write_led_action(out: &mut String, lines: &[LedLine], off: &[LedLine]) {
    if let [LedLine::Show { targets, show }] = lines
        // "This key" is a `targets` line's only.
        && !targets.iter().any(|t| matches!(t, LedTarget::ThisKey(_)))
        && let Some(off) = match off {
            [] => Some(String::new()),
            [
                LedLine::Show {
                    targets: t,
                    show: LedState::Sequence(s),
                },
            ] if t == targets => Some(format!(", off_sequence = {}", string(&s.name))),
            [
                LedLine::Show {
                    targets: t,
                    show: LedState::Solid(c),
                },
            ] if t == targets => Some(format!(", off = \"{c}\"")),
            _ => None,
        }
        && !matches!(show, LedState::Sequence(s) if s.name.is_empty())
    {
        let shown = match show {
            LedState::Solid(c) | LedState::Blink { color: c, .. } => format!("color = \"{c}\""),
            LedState::Sequence(s) => format!("sequence = {}", string(&s.name)),
        };
        // One target as before (`device`, `led` or `group`), several as a list.
        let targets = match targets.as_slice() {
            [one] => led_target_fields(one),
            list => format!("targets = [{}]", target_list(list)),
        };
        *out += &format!("to = {{ {targets}, {shown}{off} }}\n");
        if let LedState::Blink {
            period, between, ..
        } = show
        {
            *out += &format!("{}\n", blink_text(*period));
            if let Some(c) = between {
                *out += &format!("blink_off = \"{c}\"\n");
            }
        }
        return;
    }
    write_led_lists(out, lines, off);
}

/// `leds = [ … ]` and `leds_off = [ … ]`, one line each.
fn write_led_lists(out: &mut String, lines: &[LedLine], off: &[LedLine]) {
    for (key, list) in [("leds", lines), ("leds_off", off)] {
        if list.is_empty() {
            continue;
        }
        *out += &format!("{key} = [\n");
        for line in list {
            *out += &format!("  {},\n", led_line(line));
        }
        *out += "]\n";
    }
}

fn target_list(list: &[LedTarget]) -> String {
    list.iter()
        .map(|t| format!("{{ {} }}", led_target_fields(t)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `{ targets = [...], color = "red", blink = "fast" }` or `{ wait_ms = 4000 }`.
fn led_line(line: &LedLine) -> String {
    match line {
        LedLine::Wait(d) => format!("{{ wait_ms = {} }}", file_time::text(*d)),
        LedLine::Show { targets, show } => {
            let shown = match show {
                LedState::Solid(c) => format!("color = \"{c}\""),
                LedState::Blink {
                    color,
                    period,
                    between,
                } => {
                    let blink = blink_text(*period);
                    let off = between.map_or(String::new(), |c| format!(", blink_off = \"{c}\""));
                    format!("color = \"{color}\", {blink}{off}")
                }
                LedState::Sequence(s) => format!("sequence = {}", string(&s.name)),
            };
            format!("{{ targets = [{}], {shown} }}", target_list(targets))
        }
    }
}

/// An LED preset file (DESIGN.md "The LED canvas", point 16): `[led_preset]` with its name, lists and toggle.
pub fn write_led_preset(preset: &crate::led_preset::LedPreset) -> String {
    let mut out = preset_head("led_preset", preset.id, &preset.name);
    if preset.toggle {
        out += "toggle = true\n";
    } else if preset.on_press {
        out += "on_press = true\n";
    }
    write_led_lists(&mut out, &preset.lines, &preset.off);
    out
}

/// An app signal's file (DESIGN.md "The LED canvas", point 17): `[signal]` with its key and its lines.
pub fn write_signal(signal: crate::signal::AppSignal, lines: &[LedLine]) -> String {
    let mut out = format!(
        "format = {PROFILE_FORMAT}\n\n[signal]\nsignal = {}\n",
        string(signal.key())
    );
    write_led_lists(&mut out, lines, &[]);
    out
}

/// `steps = [ … ]`, one step a line: a group as a `down`, its steps, an `up`, a recorded wait marked `recorded = true` (DESIGN.md "The stack editor", point 9).
fn write_macro_steps(out: &mut String, m: &crate::macros::Macro) {
    *out += "steps = [\n";
    for step in m.flat() {
        *out += &format!("  {{ {} }},\n", flat_text(step));
    }
    *out += "]\n";
}

/// `set_axis = { stepped_axis = "sa5", to = 21 }` (DESIGN.md "Set an axis"); no axis: its place alone.
fn set_axis_text(s: &crate::set_axis::SetAxis, profile: &Profile) -> String {
    let there =
        |a: &InputRef| crate::stepped::stepped_of(*a).is_some_and(|i| i < profile.stepped.len());
    let axis = (s.axis.filter(there))
        .map(|a| input_fields(a, profile) + ", ")
        .unwrap_or_default();
    let to = percent(crate::travel::Travel(s.to));
    format!("set_axis = {{ {axis}to = {to} }}")
}

/// `rows = [ … ]`, a cycle's rows, one a line: `{ steps = [{ vjoy = 1, button = 21 }] }` (DESIGN.md "The cycle").
fn write_cycle_rows(out: &mut String, rows: &[crate::cycle::CycleRow], profile: &Profile) {
    *out += "rows = [\n";
    for row in rows {
        let steps: Vec<String> = match &row.plays {
            crate::cycle::Plays::Steps(m) => (m.flat().iter())
                .map(|s| format!("{{ {} }}", flat_text(s)))
                .collect(),
            crate::cycle::Plays::SetAxis(s) => {
                vec![format!("{{ {} }}", set_axis_text(s, profile))]
            }
        };
        // The game state it sets (step 5), by name as any game input.
        let sets = (row.sets)
            .map(|t| format!(", sets = {{ {} }}", input_fields(t, profile)))
            .unwrap_or_default();
        *out += &format!("  {{ steps = [{}]{sets} }},\n", steps.join(", "));
    }
    *out += "]\n";
}

/// One step of a macro's timeline as the file writes it, without its braces.
fn flat_text(step: &Flat) -> String {
    match step {
        Flat::Tap { target, hold } => {
            let mut t = target_fields(target);
            if let Some(hold) = hold {
                t += &format!(", hold_ms = {}", hold.as_millis());
            }
            t
        }
        Flat::Down(target) => format!("down = {{ {} }}", target_fields(target)),
        Flat::Up(target) => format!("up = {{ {} }}", target_fields(target)),
        Flat::Wait(w) if w.until.is_some() => {
            wait_until_text(w.length, w.until.as_ref().expect("just looked"))
        }
        Flat::Wait(w) if w.recorded => {
            format!("wait_ms = {}, recorded = true", file_time::text(w.length))
        }
        Flat::Wait(w) => format!("wait_ms = {}", file_time::text(w.length)),
    }
}

/// A macro preset file (DESIGN.md "The stack editor", point 9): `[macro_preset]` with its name and steps.
pub fn write_macro_preset(preset: &crate::macro_preset::MacroPreset) -> String {
    let mut out = preset_head("macro_preset", preset.id, &preset.name);
    write_macro_steps(&mut out, &preset.steps);
    out
}

/// A saturation preset file (DESIGN.md "Saturation"): `[saturation_preset]` with its name and maximum.
pub fn write_saturation_preset(preset: &crate::saturation::SaturationPreset) -> String {
    preset_head("saturation_preset", preset.id, &preset.name) + &format!("max = {}\n", preset.max)
}

/// An axis action's output, as fields: `vjoy = 1, axis = "x"`, or a game's axis (output to the game, its axes).
fn axis_target_fields(target: &AxisTarget) -> String {
    match target {
        AxisTarget::VJoy(t) => format!("vjoy = {}, axis = \"{}\"", t.device.0, axis_name(t.axis)),
        AxisTarget::Game(g) => {
            format!(
                "game = {}, game_axis = {}",
                string(&g.game),
                string(&g.name)
            )
        }
    }
}

/// A wait linked to the game, without its braces: `wait = { ms = 3000, until = { game = "msfs", state = "gear", is = "down" } }`.
fn wait_until_text(length: Option<std::time::Duration>, until: &crate::macros::Until) -> String {
    use crate::macros::UntilReads;
    let reads = match &until.reads {
        UntilReads::State { game, state, is } => format!(
            "game = {}, state = {}, is = {}",
            string(game),
            string(state),
            string(is)
        ),
        UntilReads::Zone(zone) => format!("zone = {}", string(zone)),
    };
    let not = if until.not { ", not = true" } else { "" };
    format!(
        "wait = {{ ms = {}, until = {{ {reads}{not} }} }}",
        file_time::text(length)
    )
}
