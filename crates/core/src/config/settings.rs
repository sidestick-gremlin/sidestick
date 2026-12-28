//! The app's settings file, `settings.toml` (app-wide, not per game). Every setting has a
//! default, so a missing file or a missing section means the defaults. The reference example is
//! `docs/examples/settings.toml`; a test reads it.

use serde::Deserialize;

use super::{ConfigError, check_version};
use crate::notice::NotificationSettings;
use crate::times::Times;

/// Everything in `settings.toml`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub notifications: NotificationSettings,
    pub gui: GuiSettings,
    pub vjoy: VJoySettings,
    pub doctor: DoctorSettings,
    pub lights: LightsSettings,
    /// `[times]`: this PC's default times, whatever the profile (DESIGN.md "Default times").
    pub times: Times,
}

/// `[lights]`: this PC's lights, whatever the profile (DESIGN.md "Brightness").
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LightsSettings {
    /// The cockpit's brightness, 1 to 10 (kept within them); 10, full, by default. The app writes it once the hand stops.
    #[serde(default)]
    pub brightness: crate::brightness::Level,
}

/// `[doctor]`: what the doctor keeps between launches (DESIGN.md "The doctor", point 9, step 3). The app writes it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoctorSettings {
    /// First run is over: its checklist passed (no red) and its Continue was clicked. Missing: the doctor
    /// opens by itself at launch, first run, until it passes.
    #[serde(default)]
    pub first_run_done: bool,
    /// The checkup (the deep probes and baselines): never run, put off with "Later", or done. Read under its old name
    /// `full_check` too. Both at once don't read (a duplicate): a write of `checkup` drops the old key.
    #[serde(default, alias = "full_check")]
    pub checkup: CheckupSetting,
    /// The LED models already asked "help us add it?" (DESIGN.md "LED control", unknown devices), answered either way:
    /// never asked again on this PC. Each `"044F:B687"`, the USB vendor and product IDs ([`led_model`]).
    #[serde(default)]
    pub led_asked: Vec<String>,
}

impl DoctorSettings {
    /// This LED model was asked already.
    pub fn led_asked(&self, vid: u16, pid: u16) -> bool {
        let model = led_model(vid, pid);
        self.led_asked
            .iter()
            .any(|m| m.eq_ignore_ascii_case(&model))
    }
}

/// A model as `[doctor] led_asked` keeps it: `"044F:B687"`.
pub fn led_model(vid: u16, pid: u16) -> String {
    format!("{vid:04X}:{pid:04X}")
}

/// `[doctor] checkup`: `"never"` (the default), `"later"` or `"done"`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckupSetting {
    #[default]
    Never,
    Later,
    Done,
}

/// `[vjoy]`: this PC's vJoy devices as the user wants them handled (DESIGN.md "vJoy control", point 7).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VJoySettings {
    /// vJoy devices to leave alone, by number: the pre-map never grows them nor proposes a device on them, in any
    /// profile (per PC, not in the profile, which is shared). The pre-map's vJoy cards set it.
    #[serde(default)]
    pub leave_alone: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSettings {
    #[allow(dead_code, reason = "checked by check_version")]
    format: u32,
    #[serde(default)]
    notifications: NotificationSettings,
    #[serde(default)]
    gui: GuiSettings,
    #[serde(default)]
    vjoy: VJoySettings,
    #[serde(default)]
    doctor: DoctorSettings,
    #[serde(default)]
    lights: LightsSettings,
    #[serde(default)]
    times: Times,
}

/// `[gui]`: the window's own settings (DESIGN.md "GUI"). The GUI changes them itself (Ctrl + / Ctrl -).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuiSettings {
    /// The UI scale in percent (bad eyesight, a big screen), from [`GuiSettings::MIN_SCALE`] to
    /// [`GuiSettings::MAX_SCALE`]; 100 by default.
    #[serde(default = "GuiSettings::default_scale")]
    pub scale: u16,
    /// The tutorial tips already seen (DESIGN.md "Tutorials"), by name: not shown again. Emptied to see them all
    /// again.
    #[serde(default)]
    pub tips_seen: Vec<String>,
    /// How new actions start, per kind (`vjoy_button`, `key`, `mouse`, `switch`), when the user set a default in
    /// an action's editor; a kind not here opens its editor when added.
    #[serde(default)]
    pub new_actions: std::collections::BTreeMap<String, crate::stack_edit::NewStyle>,
    /// Switching on hides the window to the tray (DESIGN.md GUI "Views and navigation" point 4). Off by default.
    #[serde(default)]
    pub tray: bool,
    /// The app starts in the tray: no window, switched on by itself; the window shows when it can't switch on, or would
    /// ask first. Off by default.
    #[serde(default)]
    pub start_in_tray: bool,
    /// The app switches on as it starts (DESIGN.md "Engine states": Off by default), with the last used profile; the
    /// doctor's Startup line sets it. Not during first run: the doctor comes first.
    #[serde(default)]
    pub start_on: bool,
    /// Where the live output window was when it last closed (DESIGN.md "Live output display", point 6): it opens
    /// there again. The app writes it; none: the default size, near the main window.
    #[serde(default)]
    pub live_window: Option<WindowPlace>,
    /// Where the main window was when it last closed, and whether maximized: it opens there again.
    /// The app writes it; none: centered on the main monitor.
    #[serde(default)]
    pub main_window: Option<WindowPlace>,
    /// How the window draws (the lag behind the game): with the graphics card (`"gpu"`, the default), or on the card
    /// through DX12 (`"dx12"`: wgpu picks Vulkan on a Radeon), or with the processor (`"cpu"`: Windows' own software
    /// drawing, WARP), the fallbacks, in that order, if the game still holds the card while our window has the focus.
    /// Read at launch.
    #[serde(default)]
    pub drawing: Drawing,
    /// The window's GPU priority follows the focus (high while ours has it, normal otherwise). `false`: never
    /// asked of Windows, for the GPU crash's trial (every window crash in its drawing came near a
    /// switch). Read at launch.
    #[serde(default = "GuiSettings::default_gpu_priority")]
    pub gpu_priority: bool,
    /// Hold inputs' key combination (DESIGN.md "Hold inputs"): `Ctrl+Shift+A` by default, a letter by its place on
    /// QWERTY ([`crate::hold_key`]). Registered with Windows only while On.
    #[serde(default = "GuiSettings::default_hold_key")]
    pub hold_key: String,
    /// The last version whose opening words were read (DESIGN.md "The doctor" point 9, step 4, the onboarding): none
    /// at the first install (the disclaimer first), another one on a new version (what's new first). The app writes it.
    #[serde(default)]
    pub last_version_seen: Option<String>,
    /// The language picked (DESIGN.md "Settings", Language): `"en"` or `"fr"`. None, or a code the app doesn't speak:
    /// Windows' own language (French Windows → French, any other → English). The app writes it.
    #[serde(default)]
    pub language: Option<String>,
    /// SideStick asks for newer versions, its own and the add-ons', as it starts (DESIGN.md "Settings", Updates). Off by
    /// default: nothing is asked unless the user wants it.
    #[serde(default)]
    pub check_at_start: bool,
    /// "Skip this version": the title bar says nothing of this one.
    #[serde(default)]
    pub skip_update: Option<String>,
}

/// `[gui] drawing`: see [`GuiSettings::drawing`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Drawing {
    #[default]
    Gpu,
    Dx12,
    Cpu,
}

/// A window's outer corner and inside size, in the GUI's points (`{ x = 100, y = 80, width = 460, height = 520 }`);
/// the main window's also `maximized = true` when it was (the place under it kept).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub maximized: bool,
}

impl GuiSettings {
    pub const MIN_SCALE: u16 = 50;
    pub const MAX_SCALE: u16 = 300;

    fn default_scale() -> u16 {
        100
    }

    fn default_gpu_priority() -> bool {
        true
    }

    fn default_hold_key() -> String {
        crate::hold_key::DEFAULT.to_string()
    }

    /// The scale as a factor, kept within its bounds.
    pub fn scale_factor(&self) -> f32 {
        f32::from(self.scale.clamp(Self::MIN_SCALE, Self::MAX_SCALE)) / 100.0
    }
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            scale: Self::default_scale(),
            tips_seen: Vec::new(),
            new_actions: std::collections::BTreeMap::new(),
            tray: false,
            start_in_tray: false,
            start_on: false,
            live_window: None,
            main_window: None,
            drawing: Drawing::Gpu,
            gpu_priority: true,
            hold_key: Self::default_hold_key(),
            last_version_seen: None,
            check_at_start: false,
            skip_update: None,
            language: None,
        }
    }
}

/// Reads a settings file (format version [`FORMAT_VERSION`](super::FORMAT_VERSION)).
pub fn parse_settings(text: &str) -> Result<Settings, ConfigError> {
    check_version(text)?;
    let file: FileSettings = toml::from_str(text).map_err(ConfigError::Syntax)?;
    Ok(Settings {
        notifications: file.notifications,
        gui: file.gui,
        vjoy: file.vjoy,
        doctor: file.doctor,
        lights: file.lights,
        times: file.times,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice::{Cue, NoticeKind};

    const EXAMPLE: &str = include_str!("../../../../docs/examples/settings.toml");

    #[test]
    fn the_example_parses() {
        let settings = parse_settings(EXAMPLE).unwrap();
        assert!(settings.notifications.sound);
        assert_eq!(
            settings.notifications.cue_for(NoticeKind::DeviceGone),
            Some(Cue::Alert)
        );
        assert_eq!(settings.gui.scale_factor(), 1.0);
        assert_eq!(settings.vjoy.leave_alone, [1]);
        let styled = parse_settings(
            "format = 1\n[gui.new_actions.vjoy_button]\nhow = \"toggle\"\ninverted = true\n\n\
             [gui.new_actions.switch]\nhow = \"temporary\"\npresses = \"long\"",
        )
        .unwrap();
        assert_eq!(styled.gui.new_actions.len(), 2);
        assert!(styled.gui.new_actions["vjoy_button"].inverted);
        assert!(parse_settings("format = 1\n[gui.new_actions.key]\nhow = \"sideways\"").is_err());
        let huge = parse_settings("format = 1\n[gui]\nscale = 1000").unwrap();
        assert_eq!(huge.gui.scale_factor(), 3.0, "kept within its bounds");
        assert!(!settings.gui.tray, "the tray is off by default");
        assert!(!settings.gui.start_in_tray, "so is starting in it");
        assert!(!settings.gui.start_on, "the app starts Off");
        assert!(settings.doctor.first_run_done);
        assert_eq!(settings.doctor.checkup, CheckupSetting::Later);
        let fresh = parse_settings("format = 1").unwrap();
        assert!(!fresh.doctor.first_run_done, "no mark: first run");
        assert_eq!(fresh.doctor.checkup, CheckupSetting::Never);
        let old = parse_settings("format = 1\n[doctor]\nfull_check = \"done\"").unwrap();
        assert_eq!(
            old.doctor.checkup,
            CheckupSetting::Done,
            "its old name still reads"
        );
        assert!(
            settings.doctor.led_asked(0x044F, 0xB687),
            "the example's model, asked"
        );
        assert!(!settings.doctor.led_asked(0x044F, 0xB688));
        assert!(!fresh.doctor.led_asked(0x044F, 0xB687));
        assert!(
            parse_settings(
                "format = 1
[doctor]
checkup = \"soon\""
            )
            .is_err()
        );
        assert_eq!(
            settings.gui.drawing,
            super::Drawing::Gpu,
            "the graphics card by default"
        );
        assert_eq!(
            parse_settings(
                "format = 1
[gui]
drawing = \"cpu\""
            )
            .unwrap()
            .gui
            .drawing,
            super::Drawing::Cpu
        );
        assert_eq!(
            parse_settings(
                "format = 1
[gui]
drawing = \"dx12\""
            )
            .unwrap()
            .gui
            .drawing,
            super::Drawing::Dx12
        );
        assert!(
            parse_settings(
                "format = 1
[gui]
drawing = \"magic\""
            )
            .is_err()
        );
        assert!(
            parse_settings("format = 1\n[gui]\nstart_in_tray = true")
                .unwrap()
                .gui
                .start_in_tray
        );
        assert!(
            parse_settings("format = 1\n[gui]\ntray = true")
                .unwrap()
                .gui
                .tray
        );
        assert_eq!(
            settings.gui.live_window, None,
            "the example has no place: the default"
        );
        let placed = parse_settings(
            "format = 1
[gui]
live_window = { x = -1800, y = 40, width = 460, height = 520 }",
        )
        .unwrap();
        assert_eq!(
            placed.gui.live_window,
            Some(WindowPlace {
                x: -1800,
                y: 40,
                width: 460,
                height: 520,
                maximized: false,
            }),
            "a screen left of the main one: x below 0"
        );
        assert!(settings.gui.gpu_priority, "on unless said");
        assert!(
            !parse_settings("format = 1\n[gui]\ngpu_priority = false")
                .unwrap()
                .gui
                .gpu_priority
        );
        let main = parse_settings(
            "format = 1
[gui]
main_window = { x = 200, y = 100, width = 1200, height = 760, maximized = true }",
        )
        .unwrap();
        assert_eq!(
            main.gui.main_window,
            Some(WindowPlace {
                x: 200,
                y: 100,
                width: 1200,
                height: 760,
                maximized: true,
            }),
            "the main window's place, maximized over it"
        );
        assert!(
            parse_settings(
                "format = 1
[gui]
live_window = { x = 1, y = 2 }"
            )
            .is_err()
        );
    }

    #[test]
    fn the_brightness_is_full_unless_said_and_never_black() {
        use crate::brightness::Level;
        let read = |text: &str| parse_settings(text).map(|s| s.lights.brightness);
        assert_eq!(read("format = 1").unwrap(), Level::FULL);
        assert_eq!(read(EXAMPLE).unwrap(), Level::FULL);
        let at = |n: &str| read(&format!("format = 1\n[lights]\nbrightness = {n}"));
        assert_eq!(at("3").unwrap().get(), 3);
        assert_eq!(at("0").unwrap(), Level::LOWEST);
        assert_eq!(at("90").unwrap(), Level::FULL);
        assert!(at("\"low\"").is_err());
    }

    #[test]
    fn the_default_times_are_the_apps_own_unless_said() {
        use crate::times::{TimeOf, Times};
        let read = |text: &str| parse_settings(text).map(|s| s.times);
        assert_eq!(read("format = 1").unwrap(), Times::default());
        // The example says each one, as the app has it.
        assert_eq!(read(EXAMPLE).unwrap(), Times::default());
        for of in TimeOf::ALL {
            assert!(EXAMPLE.contains(&format!("\n{} = ", of.key())), "{of:?}");
        }
        let t = read("format = 1\n[times]\nlong_press_ms = 450\nstrip_ms = 1").unwrap();
        assert_eq!(t.get(TimeOf::LongPress).as_millis(), 450);
        assert_eq!(t.get(TimeOf::Strip).as_millis(), 500, "kept in its range");
        assert_eq!(t.get(TimeOf::MacroWait), TimeOf::MacroWait.built_in());
        let err = read("format = 1\n[times]\nlong_pres_ms = 450").unwrap_err();
        assert!(err.to_string().contains("long_pres_ms"), "{err}");
    }
    #[test]
    fn only_the_format_means_the_defaults() {
        assert_eq!(parse_settings("format = 1").unwrap(), Settings::default());
    }

    #[test]
    fn unknown_sections_and_a_missing_format_are_errors() {
        assert!(parse_settings("format = 1\n[sound]\non = true").is_err());
        assert!(matches!(
            parse_settings("[notifications]\nsound = false"),
            Err(ConfigError::MissingFormat)
        ));
    }

    /// A section of the wrong type is refused: the window edits settings.toml only once it reads (`gui = 1` would crash
    /// the edit). An empty list reads as an empty section (serde), so the window's edits check each section's type too.
    #[test]
    fn a_section_of_the_wrong_type_is_an_error() {
        assert!(parse_settings("format = 1\ngui = 1").is_err());
        assert!(parse_settings("format = 1\nvjoy = [1]").is_err());
        assert!(parse_settings("format = 1\ngui = { scale = 120 }").is_ok());
    }
}
