//! Mapping model, curves, deadzones and config parsing.
//!
//! Pure Rust with no platform dependencies, so everything here builds and is tested on any OS.
//!
//! - [`input`]: what devices report (axes, buttons, hats), normalized.
//! - [`output`]: where values go (vJoy now; keyboard, mouse, LEDs, mode switches later).
//! - [`axis`]: the axis setup (deadzones, response curve, invert), the body of an axis preset.
//! - [`button`]: the button setup (held, inverted, pulse).
//! - [`preset`]: axis presets, each in its own file, used by reference.
//! - [`profile`]: profiles, action stacks and actions.
//! - [`condition`]: conditions on stacks and actions (milestone 2).
//! - [`keys`]: keyboard keys and mouse buttons, by name.
//! - [`led`]: device LEDs: which LED, what color.
//! - [`macros`]: macros, their steps and how a run goes.
//! - [`modes`]: the active modes: base layer, overlays, switches.
//! - [`inherit`]: an inherited stack made a mode's own (copy, or an empty one).
//! - [`eval`]: turns the current input state into output values, following a profile.
//! - [`hold`]: hold inputs, every axis held where it is while tuning by feel.
//! - [`passthrough`]: the basic remap, each device straight to a vJoy device.
//! - [`bindings`]: which physical device each internal device ID means on this PC, and how we recognize it.
//! - [`calibration`]: a device's calibration (rest band, ends, noise filter) and the capture's analysis.
//! - [`health`]: live health, its first case: spikes watched on every report, filtered on a yes.
//! - [`level`]: the levels, one ladder from bad to good (red … green), and what each one does.
//! - [`notice`]: notifications: typed notices, their levels, sounds, merged repeats.
//! - [`times`]: this PC's default times, what an action at its default follows.
//! - [`app_update`]: SideStick's own newer version: the signed file that says what's out.
//! - [`config`]: profile, bindings and settings files (TOML).

pub mod app_update;
pub mod axis;
pub mod axis_rest;
pub mod bindings;
pub mod brand;
pub mod brightness;
pub mod build;
pub mod button;
pub mod calibration;
pub mod capture_keep;
pub mod check;
pub mod condition;
pub mod condition_edit;
pub mod config;
pub mod cycle;
pub mod device_map;
pub mod drives;
pub mod eval;
pub mod export;
pub mod forget;
pub mod game;
pub mod game_state_edit;
pub mod go;
pub mod health;
pub mod hold;
pub mod hold_key;
pub mod inherit;
pub mod input;
pub mod keys;
pub mod last_session;
pub mod led;
pub mod led_layout;
pub mod led_preset;
pub mod level;
pub mod limits;
pub mod macro_preset;
pub mod macros;
pub mod merge_edit;
pub mod mode_edit;
pub mod modes;
pub mod modifier;
pub mod notice;
pub mod output;
pub mod park;
pub mod passthrough;
pub mod pre_map;
pub mod preset;
pub mod preset_store;
pub mod profile;
pub mod restore_check;
pub mod saturation;
pub mod screen;
pub mod set_axis;
pub mod setup;
pub mod shared;
pub mod signal;
pub mod stack_edit;
pub mod stepped;
pub mod tell_apart;
pub mod times;
pub mod travel;
pub mod trim;
pub mod vjoy_drivers;
pub mod vjoy_setup;
pub mod waits;
pub mod which_device;

/// Whether two zone, merge or mode names are one name: case aside, as profile files read them ("high" and "High"
/// are one zone). The one name compare, used everywhere a name is checked or matched.
pub fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

/// Whether `name` can be given: not empty, and none of `others` (the other items' names, the one renamed left out by
/// the caller) is the same name, spaces around aside. The one "is this name free" rule, in core and the GUI alike.
pub fn name_free<'a>(name: &str, others: impl IntoIterator<Item = &'a str>) -> bool {
    let name = name.trim();
    !name.is_empty() && !others.into_iter().any(|o| same_name(o.trim(), name))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_are_compared_case_aside_beyond_ascii_too() {
        assert!(super::same_name("High", "high"));
        assert!(super::same_name("Élan", "élan"));
        assert!(!super::same_name("High", "Higher"));
    }

    #[test]
    fn a_name_is_free_unless_empty_or_taken_case_and_spaces_aside() {
        use super::name_free;
        assert!(name_free("Gear", ["Flaps", "Lights"]));
        assert!(!name_free("  ", ["Flaps"]));
        assert!(!name_free("équipe ", [" Équipe"]));
        assert!(!name_free("FLAPS", ["Flaps"]));
    }
}
