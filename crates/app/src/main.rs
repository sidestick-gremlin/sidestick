//! SideStick: joystick remapper. Milestone 1 CLI: `list`, `bind`, `passthrough`, `run`, `monitor`,
//! `identify`, `check`, `trace`.
//!
//! The release zip's exe is a windowed program (the `windowed` feature, `tools/release.ps1`): no console on a
//! double-click. Every build made by hand stays a console one.
#![cfg_attr(feature = "windowed", windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use sidestick_core::config;
use sidestick_core::input::Axis;

#[cfg(windows)]
mod addon_store;
#[cfg(windows)]
mod addon_zip;
#[cfg(windows)]
mod addons;
#[cfg(windows)]
mod app_update;
#[cfg(windows)]
mod backup;
#[cfg(windows)]
mod bindings;
#[cfg(windows)]
mod brightness;
#[cfg(windows)]
mod checkup;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod console;
#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod device_map;
#[cfg(windows)]
mod device_view;
#[cfg(windows)]
mod devices;
#[cfg(windows)]
mod dim_guard;
#[cfg(windows)]
mod doctor;
#[cfg(windows)]
mod edits;
#[cfg(windows)]
mod fake_addon;
#[cfg(windows)]
mod fake_spikes;
#[cfg(windows)]
mod fake_twins;
#[cfg(windows)]
mod fetch;
#[cfg(windows)]
mod file_undo;
#[cfg(windows)]
mod finder;
#[cfg(windows)]
mod forget;
#[cfg(windows)]
mod game_axes;
mod games;
#[cfg(windows)]
mod gpu_watch;
#[cfg(windows)]
mod gui;
mod guide;
mod health;
#[cfg(windows)]
mod hidhide;
#[cfg(windows)]
mod hold_key;
#[cfg(windows)]
mod holder;
#[cfg(windows)]
mod home;
#[cfg(windows)]
mod last_session;
#[cfg(windows)]
mod led_thread;
#[cfg(windows)]
mod leds;
#[cfg(windows)]
mod link;
#[cfg(windows)]
mod notify;
#[cfg(windows)]
mod off_watch;
#[cfg(windows)]
mod one_engine;
#[cfg(windows)]
mod passthrough;
#[cfg(windows)]
mod pictures;
#[cfg(windows)]
mod pre_map;
#[cfg(windows)]
mod presets;
#[cfg(windows)]
mod pretend;
#[cfg(windows)]
mod profiles;
#[cfg(windows)]
mod record;
#[cfg(windows)]
mod report;
#[cfg(windows)]
mod run;
#[cfg(windows)]
mod safe_write;
#[cfg(windows)]
mod screens;
mod session_log;
#[cfg(windows)]
mod stats;
#[cfg(windows)]
mod stops_owed;
#[cfg(windows)]
mod swap;
#[cfg(windows)]
mod trace;
#[cfg(windows)]
mod transfer;
#[cfg(windows)]
mod update_store;
#[cfg(windows)]
mod vendor_front;
#[cfg(windows)]
mod vjoy;
#[cfg(windows)]
mod vjoy_config;

#[derive(Debug, Parser)]
#[command(
    name = "sidestick",
    version,
    about = "Joystick / game-controller remapper for Windows"
)]
struct Cli {
    /// The bindings file to use (default: %APPDATA%\SideStick\bindings.toml)
    #[arg(long, global = true)]
    bindings: Option<PathBuf>,
    /// None: the window, as a double-click on the exe gives.
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Open the window (the engine's state, Switch on / off, the devices). Runs the profiles as `run` does.
    Gui {
        /// Switch on at once (the release app will, by a setting: DESIGN.md "Engine states")
        #[arg(long)]
        on: bool,
        /// Start in the tray, as `[gui] start_in_tray` does: no window, switched on by itself; the window shows
        /// when it can't switch on, or would ask first
        #[arg(long)]
        start_in_tray: bool,
    },
    /// The doctor: checks vJoy, HidHide, the devices, the LEDs and who runs as administrator for a profile, and
    /// says what to fix. Only reads; safe while the app runs.
    Doctor {
        /// The profile: a file, or the name of a profile in %APPDATA%\SideStick\profiles (default: the one
        /// Switch on starts with)
        profile: Option<String>,
        /// Print the LED details a model would share (its USB IDs, `044F:B687`), as the share dialog shows them
        #[arg(long, value_name = "VID:PID")]
        share: Option<String>,
    },
    /// The doctor's checkup: DirectInput's timing and each device's open and poll; with --vjoy, a value written to each
    /// free vJoy device and read back as a game would (it moves vJoy's outputs for a second). Then each unit's baseline
    /// (from its calibration). Saved in %APPDATA%\SideStick\checkup.toml.
    Checkup {
        /// Also write to vJoy and read it back
        #[arg(long)]
        vjoy: bool,
    },
    /// Every crash so far, in %APPDATA%\SideStick\logs\crashes.log (never rotated, capped at 2 MB): where it is, how many and whether it's full.
    Crashes {
        /// Empty it (only this ever does)
        #[arg(long)]
        clear: bool,
    },
    /// List the input devices we can see, with what identifies them and their binding, and the vJoy devices.
    List,
    /// Give devices an internal ID, so profiles can use them. Devices by their number in `list`.
    Bind {
        /// The devices, by their number in `list`
        #[arg(required_unless_present = "all")]
        devices: Vec<usize>,
        /// Every connected device that isn't bound yet
        #[arg(long, conflicts_with = "devices")]
        all: bool,
        /// Keep this existing ID (and every mapping using it) for the device: a rebind
        #[arg(long)]
        id: Option<uuid::Uuid>,
        /// A name to show for the device (default: its own name)
        #[arg(long)]
        label: Option<String>,
    },
    /// Run the profiles: read the devices they use and drive vJoy, until Ctrl+C. Needs their vJoy devices free
    /// (Joystick Gremlin closed).
    Run {
        /// One profile (.toml) to run, without switching. Default: every profile in
        /// %APPDATA%\SideStick\profiles, switching by the game in front.
        profile: Option<PathBuf>,
        /// Read the devices every N milliseconds instead of waiting for them to send data
        #[arg(long, value_name = "N")]
        poll_ms: Option<u64>,
        /// Stop by itself after this many seconds (default: run until Ctrl+C)
        #[arg(long)]
        seconds: Option<f64>,
        /// Also show on the status line how long the profile logic takes per update (thinking), how long from the
        /// start of an update to vJoy (update → vJoy), and the CPU used. The session log always has them, once a minute.
        #[arg(long)]
        stats: bool,
        /// For testing the crash file: crash on purpose after this many seconds
        #[arg(long, hide = true)]
        panic_after: Option<f64>,
        /// For testing the restarts: this helper thread crashes 5 s after each start
        #[arg(long, hide = true, value_parser = ["backdoor", "watcher", "leds"])]
        panic_thread: Option<String>,
    },
    /// Write the basic remap profile: every control of each device straight to a vJoy device.
    Passthrough {
        /// Where each device goes: <device number in `list`>=<vJoy device>, e.g. `1=1 2=2 3=3 4=2`.
        /// Default: device 1 to vJoy 1, 2 to 2, and so on.
        #[arg(value_parser = parse_pair)]
        pairs: Vec<(usize, u8)>,
        /// The profile file to write
        #[arg(short, long, default_value = "passthrough.toml")]
        out: PathBuf,
        /// The profile's name
        #[arg(long, default_value = "Passthrough")]
        name: String,
        /// Replace the file if it exists
        #[arg(long)]
        force: bool,
        /// Instead: map only the inputs this profile doesn't use yet (a button added in the VPC app, say),
        /// each on the vJoy device its device already goes to. Lists every addition; the old file is kept
        /// as <profile>.toml.bak (the last 10 versions: .bak, .bak2 … .bak10).
        #[arg(long, value_name = "PROFILE", conflicts_with_all = ["pairs", "out", "name", "force"])]
        add_new: Option<PathBuf>,
    },
    /// Link a profile to a game: with the game running, pick it from the programs with a window. A second build
    /// of the same game (another folder) can share one pattern. `run` then switches to it automatically.
    Link {
        /// The profile: a file, or the name of a profile in %APPDATA%\SideStick\profiles
        profile: String,
        /// Pick this number from the list without asking
        #[arg(long)]
        pick: Option<usize>,
        /// Record the game's launch instead: run this first, start the game as usual, press Enter once
        /// playing. Finds the real game behind launchers and stubs.
        #[arg(long)]
        watch: bool,
    },
    /// What this PC learned about its programs while linking (games picked, helpers passed over).
    Known {
        /// Forget an exe (by name) or a game (by full path)
        #[arg(long, value_name = "EXE OR PATH")]
        forget: Option<String>,
    },
    /// The axis presets (one file each, in the profiles folder's `presets` folder) and where each is used.
    Presets,
    /// Copy a preset into a profile, or make a preset from an axis of a profile.
    Preset {
        #[command(subcommand)]
        action: PresetCommand,
    },
    /// Back up the app folder (profiles, bindings) into one zip: Documents\SideStick backups by default.
    Backup {
        /// The folder to put the zip in
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// Put a backup back (what's there now is backed up first).
    Restore {
        /// The backup zip
        zip: PathBuf,
    },
    /// Export a profile to one text file (`<name>.sidestick.toml`): the profile, its parked stacks, the presets it links
    /// and the devices it needs (no serial, no calibration). Documents\SideStick backups by default.
    Export {
        /// The profile: its name or its file
        profile: String,
        /// The file to write
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// Import a profile's export: a name taken gets a number, presets reused or kept beside yours, each device found
    /// here by its vendor and controls; a tie (two that fit) is left missing here (the window asks).
    Import {
        /// The `.sidestick.toml` file
        file: PathBuf,
    },
    /// The window's restore, once it has quit (not for the user): waits for that process, replaces the setup with the
    /// backup, then opens the window again.
    #[command(hide = true)]
    RestoreAfter {
        zip: PathBuf,
        #[arg(long)]
        pid: u32,
    },
    /// A new version, started by the one it replaces (not for the user): it runs on this PC. Never changes.
    #[command(hide = true)]
    UpdateReady,
    /// The same, once the old version has quit: puts its files in place, then opens SideStick. Its arguments never change,
    /// only grow: an older SideStick passes them.
    #[command(hide = true)]
    UpdateAfter {
        /// The exe to replace
        #[arg(long)]
        exe: PathBuf,
        /// The SideStick that quits
        #[arg(long)]
        pid: u32,
        /// Its version
        #[arg(long)]
        from: String,
    },
    /// A test build: this exe replaced by a zip's, never checked against a signed file.
    #[cfg(all(windows, feature = "practice"))]
    #[command(hide = true)]
    UpdateFrom { zip: PathBuf },
    /// Exchange two vJoy devices in a profile, for when a game renumbers its joysticks (Star Citizen's js1 /
    /// js2): what went to vJoy A goes to vJoy B and the other way round. The old file is kept as .bak (the last 10: .bak … .bak10).
    Swap {
        /// The profile (.toml)
        profile: PathBuf,
        /// One vJoy device (1 to 16)
        #[arg(value_parser = clap::value_parser!(u8).range(1..=16))]
        a: u8,
        /// The other one
        #[arg(value_parser = clap::value_parser!(u8).range(1..=16))]
        b: u8,
        /// Swap even if a vJoy device lacks room for what it receives
        #[arg(long)]
        force: bool,
    },
    /// Forget a device ID. Profiles that use it will see that device as offline.
    Unbind {
        /// The device ID, as `list` shows it
        id: uuid::Uuid,
    },
    /// Move one axis of a vJoy device and blink one of its buttons until Ctrl+C, to spot it in a game's
    /// binding screen. Needs the vJoy device free (Joystick Gremlin closed).
    Identify {
        /// The vJoy device (1 to 16)
        #[arg(value_parser = clap::value_parser!(u8).range(1..=16))]
        vjoy: u8,
        /// The axis to move
        #[arg(long, default_value = "x", value_parser = parse_axis)]
        axis: Axis,
        /// The button to blink
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u16).range(1..=128))]
        button: u16,
        /// Stop by itself after this many seconds (default: run until Ctrl+C)
        #[arg(long)]
        seconds: Option<f64>,
    },
    /// Device LEDs (Virpil): list the devices, set one LED, blink one to find it, back to the device's colors.
    Led {
        #[command(subcommand)]
        action: LedCommand,
    },
    /// Show the live values of every input device, until Ctrl+C.
    Monitor {
        /// Also show vJoy devices (to see what the app sends to them)
        #[arg(long)]
        vjoy: bool,
        /// How often the values are read, in milliseconds
        #[arg(long, default_value_t = 50)]
        interval_ms: u64,
    },
    /// Record one device's raw HID reports, every one, to a CSV (a dev tool, read only): the WarBRD's spikes, a
    /// firmware's before and after. Its file goes in %APPDATA%\SideStick\recordings unless --out says.
    Record {
        /// The device: its number in `list`, or its label (any part of it)
        device: String,
        /// How long, in seconds
        #[arg(long, default_value_t = 60.0)]
        seconds: f64,
        /// The CSV to write
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Record process starts / exits and foreground window changes until Ctrl+C
    /// (e.g. while a game launches). Opt-in diagnostic, read-only.
    Trace {
        /// Log file to write (default: trace-<date>-<time>.log in the current folder)
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// How often the process list is checked, in milliseconds
        #[arg(long, default_value_t = 100)]
        interval_ms: u64,
    },
    /// Check a profile file and report every problem in it.
    Check {
        /// The profile (.toml)
        file: PathBuf,
        /// Also print the profile the way the app writes it
        #[arg(long)]
        print: bool,
    },
    /// Play each notification sound once, saying what it means, and check settings.toml.
    Sounds,
    /// The notifier `run` starts for its sounds, which outlives a crash (not for the user).
    #[command(hide = true)]
    Notifier,
    /// A telemetry add-on playing a script, for trying the game telemetry with no game (not for the user;
    /// `run` starts it with SIDESTICK_FAKE_GAME in a dev build).
    #[command(hide = true)]
    FakeAddon {
        /// Says `closed` after this many seconds (the game closed), `hello` again 5 s later.
        #[arg(long)]
        close_after: Option<u64>,
        /// Ends without a word after this many seconds (a crash).
        #[arg(long)]
        die_after: Option<u64>,
        /// Says this wire version in its hello (another version).
        #[arg(long)]
        wire: Option<u32>,
        /// Needs a file (`[needs]`): ends with the "can't find it" exit code unless `--needs` names one that's there.
        #[arg(long)]
        needs_file: bool,
        /// With `--needs-file`: the file there but refused, the "can't load it" exit code.
        #[arg(long)]
        wont_load: bool,
        /// The file it needs, as SideStick passes it ("Find it…").
        #[arg(long)]
        needs: Option<std::path::PathBuf>,
    },
    /// For testing the crash file: crash on purpose.
    #[command(hide = true)]
    Crash,
}

#[derive(Debug, Subcommand)]
enum LedCommand {
    /// The devices whose LEDs we can set, numbered for the other `led` commands. Only reads.
    List,
    /// Set one LED to a color; it stays until `led reset` (or the device's own software changes it).
    Set {
        /// The device, by its number in `led list`
        device: usize,
        /// The LED: board:number, e.g. onboard:5 (boards: addon, onboard, slave, extra)
        led: sidestick_core::led::LedId,
        /// A color name (red, green, blue, yellow, cyan, magenta, white, orange, off) or #RRGGBB
        color: sidestick_core::led::Color,
    },
    /// Blink one LED until Ctrl+C, to find which one it is; then the device's own colors come back.
    Identify {
        /// The device, by its number in `led list`
        device: usize,
        /// The LED: board:number, e.g. onboard:5
        led: sidestick_core::led::LedId,
        /// Stop by itself after this many seconds (default: run until Ctrl+C)
        #[arg(long)]
        seconds: Option<f64>,
    },
    /// Every LED of the device back to the device's own colors.
    Reset {
        /// The device, by its number in `led list`
        device: usize,
    },
    /// The device's LED baseline: the colors `run` shows when no action drives an LED. Without an LED, shows
    /// it; with an LED and a color (or `none`), sets that LED (or removes it).
    Baseline {
        /// The device, by its number in `led list` (it must be bound)
        device: usize,
        /// The LED: board:number, e.g. onboard:5
        led: Option<sidestick_core::led::LedId>,
        /// A color (as for `led set`), or `none` to remove the LED from the baseline
        #[arg(requires = "led")]
        color: Option<String>,
    },
    /// Diagnostics: read each Virpil device's LED report as it is (changes nothing).
    #[command(hide = true)]
    Probe,
    /// Diagnostics: for each device plugged in of a brand whose LEDs we know, its LED interface found by its USB
    /// parent alone (DESIGN.md "Paired without asking first"), next to how `run` finds it (changes nothing).
    #[command(hide = true)]
    Pair,
}

#[derive(Debug, Subcommand)]
enum PresetCommand {
    /// The profile gets its own copy of the preset instead of the link (to change it there); the preset is
    /// untouched.
    Copy {
        /// The preset
        name: String,
        /// The profile: a file, or the name of a profile in %APPDATA%\SideStick\profiles
        profile: String,
    },
    /// Make a preset from one axis action's own setup, and link it back into every axis of that profile
    /// with exactly that setup. Lists the same setup in other profiles.
    Make {
        /// The new preset's name
        name: String,
        /// The profile: a file, or the name of a profile in %APPDATA%\SideStick\profiles
        profile: String,
        /// The stack, numbered from 1 (as `check` reports them)
        #[arg(long)]
        stack: usize,
        /// The action in that stack, numbered from 1
        #[arg(long, default_value_t = 1)]
        action: usize,
        /// Also link the same setup in the other profiles
        #[arg(long)]
        link_all: bool,
    },
}

fn main() -> ExitCode {
    // A dev build copied as `fake-addon.exe` into a test's add-ons folder runs as the fake add-on: the folder's path
    // tested end to end (fake_addon.rs `LIST_FILE`), its script from SIDESTICK_FAKE_GAME.
    #[cfg(windows)]
    if cfg!(debug_assertions)
        && std::env::current_exe().is_ok_and(|e| {
            e.file_stem()
                .is_some_and(|s| s.eq_ignore_ascii_case("fake-addon"))
        })
    {
        let words = std::env::var("SIDESTICK_FAKE_GAME").unwrap_or_default();
        let script = fake_addon::Script::from_words(&words);
        // The `needs` script (its folder's `addon.toml` with `[needs]`): the file SideStick passes must be there.
        let mut args = std::env::args().skip_while(|a| a != "--needs").skip(1);
        let found = args
            .next()
            .is_some_and(|p| std::path::Path::new(&p).is_file());
        if let Some(code) = fake_addon::needs_exit(script.needs, script.wont_load, found) {
            return ExitCode::from(code as u8);
        }
        fake_addon::fake_addon_main(script);
        return ExitCode::SUCCESS;
    }
    let parsed = Cli::try_parse();
    #[cfg(all(windows, feature = "windowed"))]
    if attaches(&parsed) {
        attach_to_terminal();
    }
    // `--help`, `--version` or a mistake: clap says it (on the terminal attached above) and exits.
    let cli = parsed.unwrap_or_else(|e| e.exit());
    let command_given = cli.command.unwrap_or(Command::Gui {
        on: false,
        start_in_tray: false,
    });
    // The crash file names the command only: its arguments may hold the user's paths.
    #[cfg(windows)]
    crash::install(&command_name(&command_given));
    #[cfg(windows)]
    let bindings = cli.bindings.unwrap_or_else(bindings::default_path);
    // What draws a key finds the user's own pictures there, a command's too.
    #[cfg(windows)]
    sidestick_draw::pictures::open(pictures::folder());
    #[cfg(not(windows))]
    let bindings = cli.bindings.unwrap_or_default();
    #[cfg(windows)]
    brightness::start();
    let code = command(command_given, &bindings);
    // The Loupedecks let go: their screens cleared.
    #[cfg(windows)]
    sidestick_input::loupedeck::hub::let_go_all();
    #[cfg(windows)]
    dim_guard::end();
    // Moved in the last second: kept.
    #[cfg(windows)]
    brightness::save(true);
    // A command that opened a session log (`doctor`, `run`) ends it: never read as "didn't end normally" at the next
    // start (DESIGN.md "The doctor" point 9, step 5). Nothing when no log was opened, or its end line is written.
    #[cfg(windows)]
    session_log::ended(sidestick_core::last_session::EndHow::CommandEnded);
    code
}

fn command(command: Command, bindings: &Path) -> ExitCode {
    match command {
        Command::Doctor {
            share: Some(model), ..
        } => crate::doctor::print_share(&model),
        Command::Doctor { profile, .. } => run_doctor(bindings, profile.as_deref()),
        Command::Checkup { vjoy } => run_checkup(bindings, vjoy),
        Command::Crashes { clear } => run_crashes(clear),
        Command::List => run_list(bindings),
        Command::Bind {
            devices,
            all,
            id,
            label,
        } => run_bind(bindings, &devices, all, id, label),
        Command::Unbind { id } => run_unbind(bindings, id),
        Command::Gui { on, start_in_tray } => run_gui(bindings, on, start_in_tray),
        Command::Run {
            profile,
            poll_ms,
            seconds,
            stats,
            panic_after,
            panic_thread,
        } => {
            #[cfg(windows)]
            if let Some(thread) = &panic_thread {
                crash::set_test_panic(thread);
            }
            #[cfg(not(windows))]
            let _ = panic_thread;
            run_run(
                bindings,
                profile.as_deref(),
                poll_ms,
                seconds,
                panic_after,
                stats,
            )
        }
        Command::Passthrough {
            pairs,
            out,
            name,
            force,
            add_new: None,
        } => run_passthrough(bindings, &pairs, &out, &name, force),
        Command::Passthrough {
            add_new: Some(profile),
            ..
        } => run_add_new(bindings, &profile),
        Command::Link {
            profile,
            pick,
            watch,
        } => run_link(&profile, pick, watch),
        Command::Known { forget } => run_known(forget.as_deref()),
        Command::Presets => run_presets(),
        Command::Preset { action } => run_preset(action),
        Command::Backup { to } => run_backup(to.as_deref()),
        Command::Restore { zip } => run_restore(&zip),
        Command::Export { profile, to } => run_export(bindings, &profile, to.as_deref()),
        Command::Import { file } => run_import(bindings, &file),
        Command::RestoreAfter { zip, pid } => run_restore_after(&zip, pid),
        #[cfg(windows)]
        Command::UpdateReady => ExitCode::from(app_update::READY),
        #[cfg(windows)]
        Command::UpdateAfter { exe, pid, from } => app_update::run_after(&exe, pid, &from),
        #[cfg(not(windows))]
        Command::UpdateReady | Command::UpdateAfter { .. } => ExitCode::FAILURE,
        #[cfg(all(windows, feature = "practice"))]
        Command::UpdateFrom { zip } => run_update_from(&zip),
        Command::Swap {
            profile,
            a,
            b,
            force,
        } => run_swap(bindings, &profile, a, b, force),
        Command::Identify {
            vjoy,
            axis,
            button,
            seconds,
        } => run_identify(vjoy, axis, button, seconds),
        Command::Led { action } => run_led(bindings, action),
        Command::Monitor { vjoy, interval_ms } => run_monitor(vjoy, interval_ms),
        Command::Record {
            device,
            seconds,
            out,
        } => run_record(bindings, &device, seconds, out),
        Command::Trace { out, interval_ms } => run_trace(out, interval_ms),
        Command::Check { file, print } => run_check(&file, print),
        Command::Sounds => run_sounds(),
        Command::Notifier => run_notifier(),
        Command::FakeAddon {
            close_after,
            die_after,
            wire,
            needs_file,
            wont_load,
            needs,
        } => {
            // The `needs` script: the "can't find it" (or "can't load it") exit code, as the MSFS add-on's.
            let on_disk = needs.as_ref().is_some_and(|p| p.is_file());
            if let Some(code) = fake_addon::needs_exit(needs_file, wont_load, on_disk) {
                return ExitCode::from(code as u8);
            }
            run_fake_addon(close_after, die_after, wire)
        }
        Command::Crash => run_crash(),
    }
}

#[cfg(windows)]
fn run_sounds() -> ExitCode {
    use sidestick_core::notice::Cue;
    let settings = match notify::load_settings() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if !settings.notifications.sound {
        println!(
            "Sounds are off in {} (`sound = false`); playing them anyway.",
            notify::settings_path().display()
        );
    }
    for cue in [Cue::Lost, Cue::Back, Cue::Alert, Cue::Profile, Cue::Warning] {
        println!("{}", notify::cue_name(cue));
        notify::play_now(cue);
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    println!(
        "Silent one? Windows' sound scheme has no sound for it (Control Panel, Sound, Sounds tab)."
    );
    ExitCode::SUCCESS
}

#[cfg(windows)]
fn run_notifier() -> ExitCode {
    notify::notifier_main();
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn run_notifier() -> ExitCode {
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_fake_addon(close_after: Option<u64>, die_after: Option<u64>, wire: Option<u32>) -> ExitCode {
    fake_addon::fake_addon_main(fake_addon::Script {
        close_after,
        die_after,
        wire,
        needs: false,
        wont_load: false,
    });
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn run_fake_addon(_: Option<u64>, _: Option<u64>, _: Option<u32>) -> ExitCode {
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_sounds() -> ExitCode {
    eprintln!("sounds only works on Windows");
    ExitCode::FAILURE
}

/// `Run { profile: … }` → `run`.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_name(command: &Command) -> String {
    let debug = format!("{command:?}");
    debug
        .split([' ', '{', '('])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

#[cfg(windows)]
fn run_gui(bindings: &Path, on: bool, start_in_tray: bool) -> ExitCode {
    let_go_of_own_console();
    // D25: a dropout while the maker's configurator is in front isn't counted.
    vendor_front::start();
    report("gui", gui::gui(bindings, on, start_in_tray))
}

/// The windowed build (the release zip's exe) has no console: a command typed in a terminal (`list`, `record`, `--help`)
/// attaches to that terminal's, so a tester can still send us its output, which lands after the prompt (the terminal
/// doesn't wait for a windowed program). The window never attaches: closing the terminal would close it too.
#[cfg(all(windows, feature = "windowed"))]
fn attach_to_terminal() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // Nothing to attach to (started from Explorer with arguments, say): the command runs, its output nowhere.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// Whether the windowed build attaches to the terminal it was typed in, decided after the parse: a command other than
/// the window's, `--help` or a mistake attach; no command (`--bindings x.toml` alone too) or `gui` never
/// (closing the terminal would close the window).
#[cfg_attr(not(all(windows, feature = "windowed")), allow(dead_code))]
fn attaches(parsed: &Result<Cli, clap::Error>) -> bool {
    match parsed {
        Ok(cli) => !matches!(cli.command, None | Some(Command::Gui { .. })),
        Err(_) => true,
    }
}

/// The exe is a console program (the CLI needs one), so a double-click gives it a console window of its own, left
/// open behind the app's. Alone in that console, the window lets it go
/// and it closes; started from a terminal, the terminal's shell shares it: kept, `launch:` lines and all.
#[cfg(windows)]
fn let_go_of_own_console() {
    use windows_sys::Win32::System::Console::{FreeConsole, GetConsoleProcessList};
    let mut ids = [0u32; 2];
    let in_it = unsafe { GetConsoleProcessList(ids.as_mut_ptr(), ids.len() as u32) };
    if in_it == 1 {
        unsafe { FreeConsole() };
    }
}

#[cfg(not(windows))]
fn run_gui(_bindings: &Path, _on: bool, _start_in_tray: bool) -> ExitCode {
    eprintln!("the GUI only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_crash() -> ExitCode {
    crash::note("crash: a test crash, on purpose");
    panic!("test crash (`sidestick crash`)");
}

#[cfg(not(windows))]
fn run_crash() -> ExitCode {
    eprintln!("crash only works on Windows");
    ExitCode::FAILURE
}

fn run_check(file: &Path, print: bool) -> ExitCode {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("can't read {}: {e}", file.display());
            return ExitCode::FAILURE;
        }
    };
    // With the add-ons here: what their axes say of a merge's levers (T12) is what the engine uses.
    #[cfg(windows)]
    let seeds: Vec<_> = (addons::found().addons.iter())
        .map(|a| a.file.seed())
        .collect();
    #[cfg(not(windows))]
    let seeds: Vec<sidestick_core::game::GameInputs> = Vec::new();
    match config::parse_profile_seeded(&text, &seeds) {
        #[cfg_attr(not(windows), allow(unused_mut))]
        Ok(mut profile) => {
            // Keys must exist on this PC's keyboard layout.
            #[cfg(windows)]
            {
                if let Err(e) = sidestick_output::keyboard::resolve(&profile.key_combos()) {
                    eprintln!("{}:\n{e}", file.display());
                    return ExitCode::FAILURE;
                }
            }
            #[cfg(windows)]
            let presets_line = match presets::check(&mut profile, file) {
                Ok(line) => line,
                Err(e) => {
                    eprintln!(
                        "{}:
{e}",
                        file.display()
                    );
                    return ExitCode::FAILURE;
                }
            };
            let actions: usize = profile.stacks.iter().map(|s| s.actions.len()).sum();
            println!(
                "OK: \"{}\", {} stacks, {actions} actions",
                profile.name,
                profile.stacks.len()
            );
            if !profile.modes.is_empty() {
                let modes: Vec<String> = (0..=profile.modes.len())
                    .map(|i| {
                        let id = sidestick_core::profile::ModeId(i);
                        let mut text = format!("\"{}\"", profile.mode_name(id));
                        if let Some(parent) = profile.mode_parent(id) {
                            text += &format!(" (in \"{}\")", profile.mode_name(parent));
                        }
                        if id == profile.start_mode {
                            text += ", start";
                        }
                        text
                    })
                    .collect();
                println!("Modes: {}", modes.join("; "));
            }
            // Each zone in device space (as written) and as the app shows it (Z2), so a one-sided throttle is
            // never a surprise.
            if !profile.zones.is_empty() {
                let zones: Vec<String> = profile
                    .stacks
                    .iter()
                    .flat_map(|s| s.actions.iter().map(move |a| (s, a)))
                    .filter_map(|(s, a)| match a.kind {
                        sidestick_core::profile::ActionKind::Zone(z) => {
                            let name = profile.zones.get(z.zone).map_or("?", |z| z.name.as_str());
                            let mode = if s.mode == sidestick_core::profile::ModeId::DEFAULT {
                                String::new()
                            } else {
                                format!(" in \"{}\"", profile.mode_name(s.mode))
                            };
                            let unit = (profile.zones.get(z.zone)).and_then(|z| z.unit.as_deref());
                            let place = match (z.number, unit) {
                                // A game number's zone: in its unit (the CLI says the key word).
                                (Some(n), Some(unit)) => {
                                    let end = |x: Option<f64>| {
                                        x.map_or("open".to_string(), |x| x.to_string())
                                    };
                                    format!("{} to {} {unit}", end(n.low), end(n.high))
                                }
                                _ => places((z.low, z.high), profile.reading(s.input)),
                            };
                            Some(format!("\"{name}\" {place}{mode}"))
                        }
                        _ => None,
                    })
                    .collect();
                println!("Zones: {}", zones.join("; "));
            }
            // Merges (T2, T3), and how their sources read.
            if !profile.merges.is_empty() {
                let merges: Vec<String> = profile
                    .merges
                    .iter()
                    .enumerate()
                    .map(|(i, m)| {
                        let how = match m.how {
                            sidestick_core::profile::MergeHow::Max => "max",
                            sidestick_core::profile::MergeHow::CenterSplit => "center-split",
                        };
                        let reads = if profile.merge_one_sided(i) {
                            "one-sided sources"
                        } else {
                            "centered sources"
                        };
                        format!("\"{}\" ({how}, {reads})", m.name)
                    })
                    .collect();
                println!("Merges: {}", merges.join("; "));
            }
            if !profile.stepped.is_empty() {
                let stepped: Vec<String> = (profile.stepped.iter())
                    .map(|a| format!("\"{}\" ({} clicks end to end)", a.name, a.clicks))
                    .collect();
                println!("Axes moved by steps: {}", stepped.join("; "));
            }
            // Parts of axes (splits, T1): which part each action reads.
            let parts: Vec<String> = profile
                .stacks
                .iter()
                .enumerate()
                .flat_map(|(i, s)| s.actions.iter().enumerate().map(move |(j, a)| (i, s, j, a)))
                .filter_map(|(i, s, j, a)| {
                    let place = places(a.part?, profile.reading(s.input));
                    Some(format!("stack {}, action {}: {place}", i + 1, j + 1))
                })
                .collect();
            if !parts.is_empty() {
                println!("Parts of axes: {}", parts.join("; "));
            }
            #[cfg(windows)]
            if let Some(line) = presets_line {
                println!("{line}");
            }
            for warning in profile.warnings() {
                println!("Warning: {warning}");
            }
            if print {
                print!("\n{}", config::write_profile(&profile));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}:\n{e}", file.display());
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run_record(bindings: &Path, device: &str, seconds: f64, out: Option<PathBuf>) -> ExitCode {
    report("record", record::run(bindings, device, seconds, out))
}

#[cfg(not(windows))]
fn run_record(_bindings: &Path, _device: &str, _seconds: f64, _out: Option<PathBuf>) -> ExitCode {
    eprintln!("record only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_trace(out: Option<PathBuf>, interval_ms: u64) -> ExitCode {
    match trace::run(out, interval_ms) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("trace failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run_trace(_out: Option<PathBuf>, _interval_ms: u64) -> ExitCode {
    eprintln!("trace only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_doctor(bindings: &Path, profile: Option<&str>) -> ExitCode {
    let loaded = match profile {
        Some(what) => match profiles::find(what) {
            Ok(l) => Some(l),
            Err(e) => {
                eprintln!("doctor failed: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => {
            let (all, _) = profiles::load_folder(&profiles::profiles_dir());
            profiles::last_used(&all)
                .or((!all.is_empty()).then_some(0))
                .map(|i| all.into_iter().nth(i).expect("an index in the list"))
        }
    };
    match doctor::run_cli(bindings, loaded.as_ref().map(|l| &l.profile)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run_doctor(_bindings: &Path, _profile: Option<&str>) -> ExitCode {
    eprintln!("doctor only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_checkup(bindings: &Path, vjoy: bool) -> ExitCode {
    report("checkup", checkup::print(bindings, vjoy))
}

#[cfg(not(windows))]
fn run_checkup(_bindings: &Path, _vjoy: bool) -> ExitCode {
    eprintln!("checkup only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_list(bindings: &Path) -> ExitCode {
    report("list", devices::list(bindings))
}

#[cfg(windows)]
fn run_bind(
    bindings: &Path,
    devices: &[usize],
    all: bool,
    id: Option<uuid::Uuid>,
    label: Option<String>,
) -> ExitCode {
    report("bind", bindings::bind(bindings, devices, all, id, label))
}

#[cfg(windows)]
fn run_unbind(bindings: &Path, id: uuid::Uuid) -> ExitCode {
    report("unbind", bindings::unbind(bindings, id))
}

#[cfg(windows)]
fn run_monitor(vjoy: bool, interval_ms: u64) -> ExitCode {
    report("monitor", devices::monitor(vjoy, interval_ms))
}

#[cfg(windows)]
fn run_identify(device: u8, axis: Axis, button: u16, seconds: Option<f64>) -> ExitCode {
    report("identify", vjoy::identify(device, axis, button, seconds))
}

/// A baseline color, or `none` (remove the LED from the baseline).
#[cfg(windows)]
fn parse_baseline_color(s: &str) -> Result<Option<sidestick_core::led::Color>, String> {
    if s.eq_ignore_ascii_case("none") {
        Ok(None)
    } else {
        s.parse().map(Some)
    }
}

/// An axis by its name in profile files.
fn parse_axis(name: &str) -> Result<Axis, String> {
    Axis::ALL
        .into_iter()
        .find(|&a| config::axis_name(a) == name)
        .ok_or_else(|| {
            let names: Vec<&str> = Axis::ALL.iter().map(|&a| config::axis_name(a)).collect();
            format!("expected one of {}", names.join(", "))
        })
}

#[cfg(windows)]
fn report<E: std::fmt::Display>(command: &str, result: Result<(), E>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{command} failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run_list(_bindings: &Path) -> ExitCode {
    eprintln!("list only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_bind(
    _bindings: &Path,
    _devices: &[usize],
    _all: bool,
    _id: Option<uuid::Uuid>,
    _label: Option<String>,
) -> ExitCode {
    eprintln!("bind only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_unbind(_bindings: &Path, _id: uuid::Uuid) -> ExitCode {
    eprintln!("unbind only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_identify(_device: u8, _axis: Axis, _button: u16, _seconds: Option<f64>) -> ExitCode {
    eprintln!("identify only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_monitor(_vjoy: bool, _interval_ms: u64) -> ExitCode {
    eprintln!("monitor only works on Windows");
    ExitCode::FAILURE
}

/// "4=2": device 4 → vJoy 2.
fn parse_pair(s: &str) -> Result<(usize, u8), String> {
    let (device, vjoy) = s
        .split_once('=')
        .ok_or_else(|| "expected <device>=<vJoy>, e.g. 4=2".to_string())?;
    let device = device
        .trim()
        .parse()
        .map_err(|_| format!("`{device}` isn't a device number"))?;
    let vjoy: u8 = vjoy
        .trim()
        .parse()
        .ok()
        .filter(|v| (1..=16).contains(v))
        .ok_or_else(|| "vJoy devices go from 1 to 16".to_string())?;
    Ok((device, vjoy))
}

#[cfg(windows)]
fn run_passthrough(
    bindings: &Path,
    pairs: &[(usize, u8)],
    out: &Path,
    name: &str,
    force: bool,
) -> ExitCode {
    report(
        "passthrough",
        passthrough::run(bindings, pairs, out, name, force),
    )
}

#[cfg(not(windows))]
fn run_passthrough(
    _bindings: &Path,
    _pairs: &[(usize, u8)],
    _out: &Path,
    _name: &str,
    _force: bool,
) -> ExitCode {
    eprintln!("passthrough only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_run(
    bindings: &Path,
    profile: Option<&Path>,
    poll_ms: Option<u64>,
    seconds: Option<f64>,
    panic_after: Option<f64>,
    stats: bool,
) -> ExitCode {
    let options = run::Options {
        poll_ms,
        seconds,
        panic_after,
        stats,
        gui: None,
        addons: None,
    };
    vendor_front::start();
    report("run", run::run(bindings, profile, &options))
}

#[cfg(not(windows))]
fn run_run(
    _bindings: &Path,
    _profile: Option<&Path>,
    _poll_ms: Option<u64>,
    _seconds: Option<f64>,
    _panic_after: Option<f64>,
    _stats: bool,
) -> ExitCode {
    eprintln!("run only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_add_new(bindings: &Path, profile: &Path) -> ExitCode {
    report(
        "passthrough --add-new",
        passthrough::add_new(bindings, profile),
    )
}

#[cfg(not(windows))]
fn run_add_new(_bindings: &Path, _profile: &Path) -> ExitCode {
    eprintln!("passthrough only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_swap(bindings: &Path, profile: &Path, a: u8, b: u8, force: bool) -> ExitCode {
    report("swap", swap::swap(bindings, profile, a, b, force))
}

#[cfg(not(windows))]
fn run_swap(_bindings: &Path, _profile: &Path, _a: u8, _b: u8, _force: bool) -> ExitCode {
    eprintln!("swap only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_link(profile: &str, pick: Option<usize>, watch: bool) -> ExitCode {
    report("link", link::link(profile, pick, watch))
}

#[cfg(not(windows))]
fn run_link(_profile: &str, _pick: Option<usize>, _watch: bool) -> ExitCode {
    eprintln!("link only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_backup(to: Option<&Path>) -> ExitCode {
    report("backup", backup::backup(to).map(|_| ()))
}

#[cfg(windows)]
fn run_restore(zip: &Path) -> ExitCode {
    report("restore", backup::restore(zip))
}

#[cfg(not(windows))]
fn run_backup(_to: Option<&Path>) -> ExitCode {
    eprintln!("backup only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_restore(_zip: &Path) -> ExitCode {
    eprintln!("restore only works on Windows");
    ExitCode::FAILURE
}

#[cfg(all(windows, feature = "practice"))]
fn run_update_from(zip: &Path) -> ExitCode {
    let done = (|| {
        let data = std::fs::read(zip).map_err(|e| e.to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let ready = app_update::prepare(&data, &exe).map_err(|e| format!("{e:?}"))?;
        ready.go().map_err(|e| format!("{e:?}"))
    })();
    report("update-from", done)
}

#[cfg(windows)]
fn run_export(bindings: &Path, what: &str, to: Option<&Path>) -> ExitCode {
    let result = (|| -> Result<(), String> {
        let loaded = profiles::find(what)?;
        let devices = bindings::load(bindings)?;
        let to = to.map_or_else(
            || transfer::export_path(&loaded.profile.name, false),
            Path::to_path_buf,
        );
        transfer::export_profile(&loaded.file, &devices, &to)?;
        println!("Exported \"{}\" into {}", loaded.profile.name, to.display());
        Ok(())
    })();
    report("export", result)
}

#[cfg(windows)]
fn run_import(bindings: &Path, file: &Path) -> ExitCode {
    use sidestick_core::export::Found;
    let result = (|| -> Result<(), String> {
        // Never under the app's feet: its window would save its own list over the new profile's files.
        if sidestick_gui::single::running() {
            return Err("SideStick is running: close it first (Quit, in its tray menu), or use Import… in it".to_string());
        }
        let devices = bindings::load(bindings)?;
        let (all, left_out) = profiles::load_folder(&profiles::profiles_dir());
        let names = profiles::names(&all, &left_out.profiles);
        let pending = transfer::read_import(file, &devices, &names)?;
        for d in &pending.plan.devices {
            let label = &d.device.label;
            let label_of = |id: &sidestick_core::input::DeviceId| {
                devices
                    .get(*id)
                    .map_or_else(|| id.0.to_string(), |b| b.label.clone())
            };
            match &d.found {
                Found::Kept => println!("   {label}: this PC's, kept"),
                Found::One(here) => println!("   {label}: found here, {}", label_of(here)),
                Found::Tie(c) => println!(
                    "   {label}: {} fit ({}), left missing: the window asks which",
                    c.len(),
                    c.iter().map(label_of).collect::<Vec<_>>().join(", ")
                ),
                Found::Missing => println!("   {label}: missing here"),
            }
        }
        let done = transfer::apply_import(&pending, &Default::default(), bindings)?;
        println!("Imported \"{}\" into {}", done.name, done.file.display());
        if done.reused > 0 {
            println!(
                "   {} reused (the same here)",
                devices::count(done.reused, "preset", "presets")
            );
        }
        for (from, to) in &done.renamed {
            println!(
                "   preset \"{from}\" kept beside yours as \"{to}\" (another with its ID here)"
            );
        }
        for link in &done.unlinked {
            println!("   game link \"{link}\" left out: another profile here has it");
        }
        Ok(())
    })();
    report("import", result)
}

/// The window's restore (DESIGN.md "Files, storage and import / export"): it has quit, so nothing writes over what comes
/// back; its result is a note the next window reads.
#[cfg(windows)]
fn run_restore_after(zip: &Path, pid: u32) -> ExitCode {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: a handle opened here, waited on and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 20_000);
            CloseHandle(h);
        }
    }
    // The window gone, its mutex too: one more check, a window from elsewhere is never written under.
    let note = if sidestick_gui::single::running() {
        "failed\nSideStick was still running".to_string()
    } else {
        match transfer::restore_replace(zip) {
            Ok(r) => format!(
                // Then the zip's names left out, not ours, one a line.
                "ok\n{}\n{}{}",
                r.backup
                    .map(|b| b.display().to_string())
                    .unwrap_or_default(),
                r.aside.display(),
                r.left_out
                    .iter()
                    .map(|n| format!("\n{n}"))
                    .collect::<String>()
            ),
            Err(e) => format!("failed\n{e}"),
        }
    };
    let _ = std::fs::create_dir_all(profiles::app_dir());
    let _ = std::fs::write(transfer::restore_note(), &note);
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).spawn();
    }
    if note.starts_with("ok") {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(not(windows))]
fn run_export(_bindings: &Path, _what: &str, _to: Option<&Path>) -> ExitCode {
    eprintln!("export only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_import(_bindings: &Path, _file: &Path) -> ExitCode {
    eprintln!("import only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_restore_after(_zip: &Path, _pid: u32) -> ExitCode {
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_led(bindings: &Path, action: LedCommand) -> ExitCode {
    let result = match action {
        LedCommand::List => leds::list(bindings),
        LedCommand::Set { device, led, color } => leds::set(bindings, device, led, color),
        LedCommand::Identify {
            device,
            led,
            seconds,
        } => leds::identify(bindings, device, led, seconds),
        LedCommand::Reset { device } => leds::reset(bindings, device),
        LedCommand::Probe => leds::probe(),
        LedCommand::Pair => leds::pair(bindings),
        LedCommand::Baseline { device, led, color } => match (led, color) {
            (Some(led), Some(color)) => parse_baseline_color(&color)
                .and_then(|color| leds::baseline(bindings, device, Some((led, color)))),
            (None, _) => leds::baseline(bindings, device, None),
            (Some(_), None) => Err("give the LED a color, or `none` to remove it".to_string()),
        },
    };
    report("led", result)
}

#[cfg(not(windows))]
fn run_led(_bindings: &Path, _action: LedCommand) -> ExitCode {
    eprintln!("led only works on Windows");
    ExitCode::FAILURE
}

/// A place on an axis for `check`: as written (device space, Z2), then as the app shows it. "80 to 100 % of
/// travel, shown 60 to 100 % (centered)".
fn places(
    (low, high): (
        sidestick_core::travel::Travel,
        sidestick_core::travel::Travel,
    ),
    reading: sidestick_core::travel::Reading,
) -> String {
    let (a, b) = sidestick_core::travel::shown_range((low, high), reading);
    let how = match reading {
        None => "centered",
        Some(false) => "one-sided",
        Some(true) => "one-sided, resting at the high stop",
    };
    format!(
        "{} to {} % of travel, shown {a} to {b} % ({how})",
        low.0, high.0
    )
}

#[cfg(windows)]
fn run_presets() -> ExitCode {
    report("presets", presets::list())
}

#[cfg(not(windows))]
fn run_presets() -> ExitCode {
    eprintln!("presets only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_preset(action: PresetCommand) -> ExitCode {
    let result = match action {
        PresetCommand::Copy { name, profile } => presets::copy(&name, &profile),
        PresetCommand::Make {
            name,
            profile,
            stack,
            action,
            link_all,
        } => presets::make(&name, &profile, stack, action, link_all),
    };
    report("preset", result)
}

#[cfg(not(windows))]
fn run_preset(_action: PresetCommand) -> ExitCode {
    eprintln!("preset only works on Windows");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn run_known(forget: Option<&str>) -> ExitCode {
    report("known", link::known(forget))
}

/// `crashes`: where every crash is written and how many; `--clear` empties it (only on demand).
#[cfg(windows)]
fn run_crashes(clear: bool) -> ExitCode {
    let log = crash::crash_log();
    let shown = crash::shown(&log);
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    let count = |test: bool| {
        (text.lines())
            .filter(|l| l.starts_with("== ") && l.ends_with(" · TEST") == test)
            .count()
    };
    let (real, tests) = (count(false), count(true));
    if !clear {
        let full = match crash::crash_log_full(&text) || text.len() as u64 >= crash::CRASH_LOG_CAP {
            true => " (full: newer crashes not written; --clear empties it)",
            false => "",
        };
        println!("{shown}: {real} crash(es), {tests} test crash(es){full}");
        return ExitCode::SUCCESS;
    }
    match std::fs::write(&log, "") {
        Ok(()) => {
            println!("{shown} emptied ({real} crash(es) and {tests} test crash(es) gone)");
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("{shown}: no crash written yet");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{shown} couldn't be emptied: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn run_crashes(_clear: bool) -> ExitCode {
    eprintln!("crashes only works on Windows");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn run_known(_forget: Option<&str>) -> ExitCode {
    eprintln!("known only works on Windows");
    ExitCode::FAILURE
}

#[cfg(test)]
mod windowed_tests {
    use super::{Cli, attaches};
    use clap::Parser;

    fn attached(args: &[&str]) -> bool {
        attaches(&Cli::try_parse_from(
            std::iter::once("SideStick").chain(args.iter().copied()),
        ))
    }

    /// What an older SideStick starts a new one with: these words never change.
    #[test]
    fn an_older_sidestick_can_start_this_one_for_an_update() {
        let args = |a: &[&str]| {
            Cli::try_parse_from(std::iter::once("SideStick").chain(a.iter().copied())).is_ok()
        };
        assert!(args(&["update-ready"]));
        let exe = r"D:\SideStick\SideStick.exe";
        assert!(args(&[
            "update-after",
            "--exe",
            exe,
            "--pid",
            "42",
            "--from",
            "0.9.1"
        ]));
    }

    #[test]
    fn only_a_command_attaches_to_the_terminal_never_the_window() {
        assert!(!attached(&[]), "a double-click");
        assert!(!attached(&["gui", "--start-in-tray"]), "the tray start");
        assert!(
            !attached(&["--bindings", "x.toml"]),
            "the window, a bindings file named"
        );
        assert!(!attached(&["--bindings", "gui.toml", "gui"]));
        assert!(attached(&["list"]));
        assert!(attached(&["record", "WarBRD", "--seconds", "60"]));
        assert!(attached(&["record", "gui"]), "a device named gui");
        assert!(attached(&["--help"]));
        assert!(
            attached(&["gui", "--help"]),
            "help is printed, not the window"
        );
        assert!(attached(&["no-such-command"]), "a mistake, said");
    }
}
