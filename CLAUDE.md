# SideStick

A joystick and game-controller remapper for Windows, written in Rust. A re-imagining of
[Joystick Gremlin](https://whitemagic.github.io/JoystickGremlin/) by WhiteMagic, written **from scratch**:
its own code, its own config format, no profile compatibility.

This file is for anyone working on the code with Claude Code (or without: it's a good first read either way).

## What it does

```
physical devices (DirectInput)  ──►  mappings (curves, deadzones, invert, …)  ──►  vJoy virtual devices  ──►  game
          │                                                                └────►  a game's add-on (MSFS)  ──►  game
          └─ hidden from games by HidHide (our process is whitelisted)
```

## Safety on a real PC

A developer's PC is often a gaming rig too, with a vJoy and HidHide setup its games depend on. So:
- **Never install, uninstall, upgrade or reconfigure vJoy or HidHide without asking.** Changing vJoy's devices breaks the bindings of games
  like Star Citizen ([EDGE_CASES R6](docs/EDGE_CASES.md)).
- Test vJoy's output with Joystick Gremlin closed: one feeder per vJoy device.
- Work that doesn't touch vJoy (reading devices, the core's logic, the GUI) is safe any time.
- **Never search a whole disk** (`dir /s C:\`, a search tool run from a drive's root): the walk reaches vJoy's device and can blue-screen
  Windows ([COMMUNITY.md](docs/COMMUNITY.md)). Search the repo or a named folder.

## The docs

- [docs/DESIGN.md](docs/DESIGN.md): the design and the reasons behind it. Follow it. A change of design is changed there too, in the same commit, where the old
  text stands: two lines that contradict each other are a bug.
- [docs/EDGE_CASES.md](docs/EDGE_CASES.md): the edge cases and how each is handled, by ID (a letter for the section, then a number: M1, P13). Add the new ones you meet.
- [docs/GLOSSARY.md](docs/GLOSSARY.md): every term we use. "JG" means Joystick Gremlin.
- [docs/RECIPES.md](docs/RECIPES.md): "how do I…?", for users. A test reads every snippet in it.
- [docs/COMMANDS.md](docs/COMMANDS.md): the commands to try and test the app, with what to expect.
- [docs/COMMUNITY.md](docs/COMMUNITY.md): what we found that nobody seems to have written down (Virpil's LED batching, …).
- [docs/IDEAS.md](docs/IDEAS.md): ideas for later and the longer design notes. [docs/ROADMAP.md](docs/ROADMAP.md): what's coming.
- [docs/gui/](docs/gui/README.md): the GUI's sketches, a standalone HTML file each. [The style guide](docs/gui/style.html) holds every shared piece on one page:
  check a new screen against it. When a sketch and DESIGN.md differ, DESIGN.md wins.
- [docs/guide/](docs/guide/index.md): the user guide, in the release zip too.

## Build and test

- Rust stable, target `x86_64-pc-windows-msvc`. The app itself runs on Windows only; the platform-independent crates build and test on macOS and Linux.
- Before a commit:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo deny check
```

## Code layout

A Cargo workspace. Packages are named `sidestick-<dir>` (a crate can't be called `core`, it clashes with Rust's own); the binary is `SideStick`.
- `crates/core`: the mapping model, curves, zones, modes, conditions, macros, config. Pure Rust, no Windows dependency, fully unit-tested.
- `crates/game-detect`: game detection (the program in front, installed games, exe patterns, switching timings), a crate of its own so other apps can reuse it.
- `crates/input`: device backends (DirectInput, the Loupedeck).
- `crates/output`: vJoy, keys and mouse, LEDs.
- `crates/doctor`: the doctor's checks, their order and their typed results.
- `crates/draw`: a device screen's picture, one drawing for the device and for the window (resvg).
- `crates/gui`: the window, its models and its words (`i18n/`).
- `crates/app`: the binary: wiring, the main loop, the command line.
- `crates/probe`: a small program sent to a tester to record what a device says.
- `crates/sign`: our own tool, never shipped: the signed list of add-ons.
- `addons/new.toml`: the add-ons told to the SideSticks that don't know them yet.
- The add-ons themselves are programs of their own that SideStick starts and talks to, each in its repo: [sidestick-msfs](https://github.com/sidestick-gremlin/sidestick-msfs). `crates/core/fixtures/` holds copies of their files, for the tests.
  What the two say to each other changes here first; SideStick keeps reading the older add-ons.

## Rules of the code

- **The hot path is sacred**: under 2 ms from a device to vJoy, 0.5 ms of it ours, a few % of one core. No wait and no I/O on it. Anything that runs on every
  update goes in the benchmark (`crates/core/tests/benchmark.rs`).
- **The GUI only shows state and sends commands**, through a small view-model layer. All logic lives in the engine's crates and the engine runs on its own thread, so the GUI
  can never add input lag.
- **`sidestick-gui` builds and tests off Windows**: a module that touches egui or the theme gets `#[cfg(windows)]`; its pure logic (timings, wording, models) sits in a module
  of its own, tested anywhere (like `loading.rs`, `axis_lines.rs`).
- **Keep `panic = "unwind"`** (Rust's default), never `"abort"`: the fail-safe (vJoy back to neutral, keys up) runs while a panic unwinds.
- **No user-facing text in the code**: all in the translation files (`crates/gui/i18n`), US English first. The engine's messages reach the GUI as typed events, never as
  sentences. The command line stays in English, its sentences in the code.
- **HidHide is never driven by us**: the doctor checks and explains, the user acts in HidHide's own tool.
- vJoy goes through `vJoyInterface.dll`, from the maintained, signed fork: https://github.com/BrunnerInnovation/vJoy. Inputs, outputs and LEDs each sit behind a trait, so another
  backend can join.
- Several vJoy devices are always supported. vJoy's own limits (8 axes, 128 buttons, 4 hats per device, 16 devices) are accepted.
- Config files are TOML. Tests for every piece of mapping or curve logic.

## Before you commit

- The licence is GPL-3.0. Every dependency's licence must be compatible and free of known advisories: `cargo deny check` (the allowed ones in `deny.toml`).
- No secret, key, personal path, device serial or tester's name, ever.
- No manufacturer's image (a stick's schematic, a photo): copyright. Only our own drawings and layout files.
- In UI text and user docs: US spelling and no comma before "and" or "or".

## Joystick Gremlin, for reference

To read, not to copy from. The original: https://github.com/WhiteMagic/JoystickGremlin. Its Ex fork: https://github.com/muchimi/JoystickGremlinEx (Python and Qt). Both are
GPL-3.0. Useful there: `dinput/` (DirectInput through DILL), `vjoy/` (vJoy's interface), `gremlin/curve_handler.py` and `gremlin/spline.py` (curves).
