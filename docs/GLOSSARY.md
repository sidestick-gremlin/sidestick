# Glossary

Terms used in this project, from general tooling to our own jargon. Add a line whenever a new term shows up.
For the commands themselves, see [COMMANDS.md](COMMANDS.md).

## Git and GitHub

| Term | Meaning |
|------|---------|
| repo (repository) | The project folder plus its full history. Ours: `sidestick-gremlin/sidestick` on GitHub. |
| clone | A local copy of a repo, linked to GitHub. |
| commit | A saved snapshot of changes, with a message saying what and why. |
| branch | A separate line of work. `main` is the reference; work happens on feature branches (e.g. `docs/led-control`). |
| push / pull | Send local commits to GitHub / bring GitHub's commits to the local copy. |
| PR (pull request) | A request to merge a branch into `main`, where changes are reviewed and checked. Written `#5`. |
| merge / squash merge | Bring a branch into `main`. Squash: all the branch's commits become one commit on `main`. |
| fork | A copy of someone else's repo under your account. "The Ex fork" is Joystick Gremlin Ex, a fork of the original (we keep none of our own). |
| `gh` | GitHub's command-line tool (create PRs, check CI, clone, …). |

## CI (Continuous Integration)

| Term | Meaning |
|------|---------|
| CI | Automatic checks GitHub runs on every push: build, tests, formatting, lints, on clean Windows and Linux machines. |
| GitHub Actions | GitHub's service that runs CI. Configured in `.github/workflows/`. |
| check / green / red | One CI job, and its result: passed / failed. We merge only when all checks are green. |

## Rust

| Term | Meaning |
|------|---------|
| crate | A Rust package (library or program). |
| workspace | Several crates in one repo, built together. Ours: `crates/core`, `game-detect`, `input`, `output`, `gui`, `app`. |
| cargo | Rust's build tool and package manager (`cargo build`, `cargo test`). |
| rustup / toolchain | Rust's installer / a given Rust version for a given target. |
| target `x86_64-pc-windows-msvc` | "64-bit Windows, built with Microsoft's toolchain", which needs the VS Build Tools. |
| `Cargo.toml` | A crate's settings file, in TOML. |
| TOML | Simple, readable config file format (like an `.ini` file). Used for our profiles. |
| fmt / clippy | `cargo fmt`: auto-formats code. `cargo clippy`: Rust's linter, flags mistakes and bad habits. |
| unit test | A small automatic test of one piece of logic (e.g. a curve), run by `cargo test` and by CI. |
| trait | Rust's "interface": a contract several implementations follow. E.g. one input-backend trait, implemented by DirectInput now, XInput later. |
| FFI | Calling code written in another language, e.g. our Rust calling `vJoyInterface.dll`. |
| thread | A separate line of execution. Our engine runs on its own thread, so the GUI can't slow input. |
| egui / eframe / wgpu | Our GUI library / its app framework / the GPU drawing layer under it. |

## Windows, devices and drivers

| Term | Meaning |
|------|---------|
| DirectInput | Windows' classic API for joysticks and game controllers. Our input source. |
| XInput | Windows' API for Xbox-style gamepads (later). |
| HID | "Human Interface Device": the USB standard joysticks, keyboards, etc. use. |
| VID / PID | Vendor ID / Product ID: numbers a USB device reports to identify its maker and model. Can change after firmware updates. |
| vJoy | A driver that creates virtual joysticks. Our app writes to them; games read them. We use the maintained fork (BrunnerInnovation). |
| feeder | The program writing to a vJoy device. Only one feeder per vJoy device at a time (so JG and our app can't drive the same one). |
| HidHide | A driver that hides physical devices from games, except for whitelisted programs (JG, later ours). |
| ViGEm | A driver that creates virtual Xbox / PlayStation gamepads (possible later output). |
| driver signing | Windows only loads drivers signed through Microsoft. Why writing our own vJoy replacement is a big step. |
| VHF | Virtual HID Framework: Windows' framework for writing virtual-device drivers (far-later idea). |
| elevated / admin | A program running with administrator rights. Normal programs can't send keystrokes to elevated ones (UIPI), see EDGE_CASES K1. |
| foreground window | The window that has focus. Used to detect which game is in front. |
| CLI | "Command-line interface": a program you use by typing commands in a terminal, like `sidestick list`, instead of clicking in a window. Our app has both: the window (`sidestick gui`) and the CLI, a developer tool that stays in English. Its commands: [COMMANDS.md](COMMANDS.md). |
| terminal / PowerShell | The window where you type commands. On Windows, Terminal opens PowerShell. |
| winget | Windows' command-line installer. |
| samply / profiler | A tool that samples which functions a running program is in, many times a second, to show where its CPU goes. On Windows it needs Microsoft's Windows Performance Toolkit (xperf). [COMMANDS.md "Profiling"](COMMANDS.md). |
| device notification | Windows telling a program that a device arrived or left. `run` lists the devices on it, plus every 10 s as a safety net. |

## Our project jargon

| Term | Meaning |
|------|---------|
| JG | Joystick Gremlin by WhiteMagic, the original work we re-imagine (and its "Ex" fork). |
| brand entry | One entry per device maker (`sidestick_core::brand`): its USB vendor IDs, its name (the home cards) and its programs, each with a role (not a game; sets LEDs; restarts the device). A new brand is one entry. Its LED control scheme is apart (`LedBrand`, in `sidestick-output`). |
| story (of toasts) | The notices about one thing that follow each other (a device offline, back, gone; a finding found, fixed), one toast for them all: each turn takes the toast's place (`Notice::story`, DESIGN.md GUI point 7). |
| wait (toast) | A notice that ends by itself (a device offline, vJoy being changed, something not answering): its toast keeps no clock until its story's next turn, a 30 s safety net in view (`Notice::waits`). |
| asking toast | A toast with buttons that waits for its answer ("Axes to calibrate": Later / Calibrate): no ✕, no clock, never to the bell. |
| Valentino (the doctor) | The setup helper: checks vJoy, HidHide and the devices, first-run help, the tester build. **Our name only: users see "the doctor"**. DESIGN.md "The doctor (Valentino)". |
| device view / actions page | The page where a device's stacks are edited. **Users see "the actions page"** (and "Home" for the profile view); "device view" is our word only, in the code and the docs for us. |
| mode lens | The device view's way of showing a profile "through" one mode (DESIGN.md "GUI", point 4): each input shows the stack of that mode, or else of the nearest mode up the tree that has one (then grayed, "from Default"). |
| press to find | Off and On: pressing (or moving) a device input lights its row in the device view; with Ctrl held, the view jumps to it. Only while our window is focused (DESIGN.md "Usability"). In Off the "finder" thread reads the devices for it. |
| Edit / Copy / New | The three buttons over a stack from another mode (the device view, on hover): look at it in its own mode, give this mode a copy, or an empty stack here (the input then does nothing in this mode). |
| game state layer | One more mode layer, between the default mode and the user's modes (IDEAS.md "The game state layer"): the game's telemetry picks which of its configs runs. The tab "Game states" on the actions page. |
| config (game state) | One item of the game state layer ("Twins", "Helicopters"): **a mode** in its own layer, holding only its differences from Default, active when one of its entries matches; picked by the game, never by a button; one active at a time, the higher in the list winning. **On screen it's "a game state"**; in our docs "config", to keep it apart from the add-on's own states. |
| entry (of a config) | One line of a config's "Used for": the add-on's state values that must all be true together ("Airplane 2 piston"), edited in the conditions editor. In the file and the code, a row (`used_for`). |
| the game's states | What a game's add-on reports ("Aircraft category", "Engine count"), each with one value at a time ("airplane", "2"). |
| game-detect | The crate holding game detection (foreground watcher, launcher libraries, switching timings), to be extracted so other apps can reuse it. |
| Vial port | The idea of a Rust replacement for Vial, the keyboard configurator, for a split keyboard. Planned outside this repo; see IDEAS.md "Keyboard ecosystem". |
| recipes | [RECIPES.md](RECIPES.md): the user doc's "how do I…?" page, real cases with their simple answer. |
| tester build | A build for people with other devices and PCs, who test on their own: guide, built-in checks, `sidestick report`. |
| diagnostics bundle / report | The zip `sidestick report` makes for a tester to send back: versions, devices, checks, logs, no personal data. |
| edge case IDs | `D1`, `P13`, `M4`…: entries in [EDGE_CASES.md](EDGE_CASES.md), letter = section. `X` = design conflicts. |
| milestone 1 / 2 | Remapping core / conditions. Always written out, never "M1" (that's an edge case). |
| profile | The mappings for one game (or generic), linked to its exe(s). Switches automatically. |
| device binding | Per-machine link between a device's internal ID and the physical device (via its fingerprint). |
| bindings file | Where this PC keeps its device bindings: `%APPDATA%\SideStick\bindings.toml`. Never shared with profiles. |
| bind / rebind | Give a device an internal ID / point an existing ID (and every mapping using it) at another device, or at the same device after a change. `sidestick bind`. |
| profiles folder | `%APPDATA%\SideStick\profiles\`: the profiles `run` switches between. |
| link / linked game | A profile linked to a game's exe (`executables`), so `run` switches to it when that game is in front. `sidestick link`. |
| known programs | What a PC learned while linking: games picked (first next time), helpers passed over (never first after 2 marks). `%APPDATA%\SideStick\known-programs.toml`, `sidestick known`. |
| status button (an input's) | The button on the right of an input's line for an axis the profile made of it: its merge (⇄) or the axis it moves by steps (⇅). Green where it's on, a gray note where it's off in the mode looked at; its menu edits, switches or deletes it. |
| hidden ID | The short ID the app gives a zone, mode, merge or stepped axis (`"z3"`, `"m2"`, `"mg4"`, `"sa5"`; `"m0"` the default mode), what everything else points at; the name is only shown. Never given twice in a profile: `next_id` in `[profile]` (DESIGN.md "Identity and names", Z11). |
| internal ID / fingerprint | Our own stable ID for a device / what we use to recognize it (VID, PID, name, serial, counts, USB path). |
| passthrough | The basic remap: each axis → same axis, each button → same button, on a vJoy device. |
| pre-map | Working name (the button's real name to be decided): home's button proposing each new device's vJoy device, then the basic remap on "Do it" (DESIGN.md "Pre-map"). |
| action stack | The ordered list of actions on one input. Each action can be a pipeline. |
| pipeline | Steps where each transforms the previous result (axis → curve → zones → virtual buttons). |
| virtual button / axis | A button or axis produced by our app (e.g. from an axis zone), with all the capabilities of a real one. |
| latch | Turns separate "in" / "out" clicks into a held state. Parked (IDEAS.md). |
| pulse, click | A press of fixed length (90 ms by default), then release, on a change of a button: on press, on release or both (for toggle switches driving in-game toggles). |
| inverted button | A button action pressed while its input is released (a switch resting "on"). |
| short / long press | A tap (released before 300 ms: a click on the release) or a hold (300 ms or more: held until the release), so one button can do two things. |
| output limit | The most an axis output goes: `limit = 0.8` = full stick gives 80 %. Not the end deadzone, which makes the output full *before* the stop. |
| center band | The center deadzone as a band `[low, high]` read as the middle; it can sit off-center. |
| device health | The doctor watching how devices behave (drift, a flickering button) plus the per-device calibration, kept in `bindings.toml`, never in a profile. DESIGN.md "Device health". |
| rest band | Where a centered stick settles when let go from each side; its middle is the true center. Measured by the calibration, for sticks that sag (a Z-extension). The deadzone the calibration captures, plus a small margin; not the center band, which is a profile's deadzone. |
| the device's axes view | The device setup's results: every axis with its range as in the curve editor, its findings marked on it (jump, noise), a tick or a warning sign per axis. Live health reuses it later. DESIGN.md "The doctor" point 9, step 4. |
| app space, user space | Our names for stored vs shown: app space is the one form a value is stored and computed in (files, core, engine); user space is what the GUI shows and the user types, a view converted at the edge, like a translation. DESIGN.md "App space and user space". |
| device space | The app space of places on an axis: 0 % at its low stop, 100 % at its high stop (calibrated travel once calibration exists), `Travel` in code. Centered, one-sided and inverted are only how the GUI shows it. Like "world space vs local space". DESIGN.md "Device space". |
| flicker (chatter) | A button switching on and off by itself, many times a second (a badly set hall sensor). The doctor reports it; we don't work around it. |
| zone | A cut of an axis that is a button of its own: `zone = { id = "z3", name = …, in = [80, 100] }` (in % of the axis's travel from its low stop, device space; the GUI shows it 0 … 100 one-sided, -100 … 100 centered), read with `from = { zone = … }` or a condition. |
| parked stacks, archive | A device removed from a profile (its card's "…" → Remove from profile) leaves its stacks in the profile's archive, `<profile>.parked` next to it, to bring them back when it's added again. |
| export / import (a profile's) | "Export…" on a profile's line saves it as one text file, `<name>.sidestick.toml`: the profile, its parked stacks, the presets it uses, its devices (no serial, no USB path) and a copy of its LED groups, never the calibration. "+ New ⌄" › "Import…" brings one in: each device found here (kept, the loose match, asked at a tie) or left missing. |
| loose match | At import: a device of this PC fits one of the profile's when the vendor and the controls (axes, buttons, hats) are the same, name and product ID ignored (Virpil lets you change both); a tie broken by the name, then the product ID. |
| tie (import) | Two or more of this PC's devices fit one of the profile's: the "Which one is which?" window asks (the Tell them apart look). The CLI's `import` leaves it missing. |
| Back up everything / Restore… | The cog's Settings, "Your setup": the whole setup as a zip (profiles, presets, settings, bindings with calibration; no logs), and putting one back: it replaces everything, the current setup zipped and moved aside first, then the app restarts. |
| merge | Two axes as one virtual axis (`[[merge]]`, `how = "max"` or `"center-split"`): toe brakes → a rudder. Read with `from = { merge = … }`. In the GUI, its stack shows on both sources ("merged axis"). |
| part (split) | A slice of an axis read as a full axis of its own: `part = [50, 100]` on an axis action (device space, like zones). Two parts = a split axis. A part rests at its low end unless inverted; the GUI's "Split" sets it at the split point. |
| merge switch | Per mode, whether a merge is merged there (its stack runs, its axes' don't) or not (the reverse); inherited down the mode tree like a stack, only the differences stored (`modes = { Ground = false }`). |
| split point | Where a split axis is cut: each part made by "Split" rests there (T7). |
| broken condition | A condition reading something gone (a merge deleted, a zone deleted): it reads that input as off, and go / no-go lists it until fixed (C13). |
| suggested choice | In a question with several choices, the one we recommend, highlighted (drawn as if hovered for now): DESIGN.md "GUI". |
| segmented choice | One outlined row of options, each a click away, the picked one filled ("Type a name"'s "Reads as": A number, Values, A range): for a few options that change what shows under them. `theme::segmented`, [style.html](gui/style.html). |
| level (warning level) | One step of the one ladder, bad to good: red (won't happen: no-go), orange (something changed or is off), yellow (probably not what you meant), blue (info: no problem, but look at that), gray (note: nothing to do), green (good: works, back, fixed); each with its shape, ⓧ ⚠ ➜ ● ⓘ ✓ (DESIGN.md GUI "Levels"). |
| key action / mouse action | A button action that sends a key or combination (`to = { key = "LCtrl+F1" }`) or a mouse button (`to = { mouse = "right" }`) instead of a vJoy button. |
| game command | A button action that sends a command to a game through its add-on (`to = { game = "msfs", command = "gear_toggle" }`): an event on the press, the release (`send = "on-release"`) or both (`send = "on-and-off"`), on any press or a short or long one, never merged with another (IDEAS.md "Output to the game"). The add-on lists its commands in `addon.toml` (`[[command]]`, format 5), each marked one-shot, holdable or "while held". |
| game axis | An axis action whose output is a game's axis through its add-on (`to = { game = "msfs", game_axis = "throttle" }`), with every axis setting: a level from -1 to 1, sent only on a change, back to the rest its add-on declares at Off and when nothing drives it. The add-on lists its axes in `addon.toml` (`[[axis]]`, format 6) and owns its game's range and direction (IDEAS.md "Output to the game", "As built, the axes' core"). |
| user's own value | A value command we haven't measured, or a plane's own `L:` name, set up by the user in the controls catalogue; its numbers are the game's own, raw (`[[addon.value]]`, a profile's copy `[[value]]`; IDEAS.md "The user's own values"). |
| value command | A game command that takes a number, a button's or an axis's: "Set to" (`set = 33`, it stays), "Hold at" (`hold = 60`, while held) or "Step" (`step = -5`, from where the game has it). Declared by its add-on (`[[value_command]]`, `addon.toml` format 10). IDEAS.md "Value commands". |
| controls catalogue | The user's own list of what SideStick sends to a game, by category ("Manage catalogue…"): the add-on's few to start with (the **demo**), then what they add from the add-on's list or type by hand. A **control** is one of them, a button's or an axis's, known by the game's own name for it (its **event**, `GEAR_TOGGLE`). The **rule** files a new one in a category by the words of its name (IDEAS.md "The controls catalogue"; its window comes next). |
| send probe | The MSFS add-on's `--send-check`: sends to the sim and reads back what moved, to answer questions with numbers before building on them. |
| macro | A list of steps (taps, down / up, waits) in a button's or a zone's action, `steps = [ … ]`, or a macro preset; optionally repeated (`repeat_ms`). Made in the macro editor (+ Add → Macro). The older `[[macro]]` sections still read (DESIGN.md "Macros"). |
| smoothing | A filter on an axis input against jitter (`smoothing = true`, 150 ms; `smoothing_ms` to tune); adds about that much lag. |
| toggle (button) | A button action whose output each press turns on, and the next one off. |
| cycle | A button action stepping through rows, one per press, in turn, sent on the release (a three-position gear lever: UP, OFF, DOWN); a hold re-arms row 1 (DESIGN.md "The cycle"). A row can set an axis too (set an axis). |
| axis preset (curve preset) | A named axis setup in its own file (`profiles\presets\curves\`), PC-wide, linked by its ID (`preset = { id = "…", name = "…" }`), edited as a whole; **Detach** (or `preset copy`) gives an axis its own copy to change. One that isn't on this PC: that axis runs straight. |
| overwatch | Our rule for what might surprise the user: warn and let the user decide. The app never changes a setup by itself; it says what it sees (a line in the level's color, a finding in the profile's list), with a link or a one-click fix, and the user chooses. E.g. A7, C10, C14. |
| shared condition | A preset's condition in one profile (DESIGN.md "A preset's condition, shared in a profile"): set once, linked to each action using that preset (by default where it's added after another action); an internal ID, never shown. |
| deadzone (center / end) | A part of the stroke that does nothing: around the middle, or just before a stop (which then reads full early). The rest is stretched so the output still covers the full range. |
| response curve | How stick position turns into output: linear, "expo" (softer around the center, classic RC setting), or a smooth curve through points the user places. |
| centered / one-sided axis | A stick rests in the middle (-1 … 0 … 1); a brake lever or throttle rests at one stop (0 … 1), so it has no center deadzone. |
| neutral | An output's rest value: axis centered, button released, hat centered. What an output gets when its input is offline or the engine is Off. |
| mode | A contextual set of changes (e.g. missile mode). Modes form a tree (inheritance). |
| base layer / overlay | The mode chosen by hard switches / modes on top of it from temporary or toggle switches. |
| covered (overlay), the pile | An overlay with a newer one over it: still active, its stacks apply where the newer one has none; it shows again once the newer one ends (EDGE_CASES M14). The overlays on, newest on top, are "the pile". |
| hard / temporary / toggle switch | Ways to enter a mode: latched / while held / press on, press off. |
| go to parent | Return to the active mode under the current one. |
| Off / On | Engine states: nothing / mappings active, edits applied at once (no third state). |
| Live edit | Gone: it became On. Older sketches say "Live edit" for what On is now. |
| live tuning | Changes applied instantly while the game runs: every edit while On. |
| condition | A test (a button or hat held, a zone on) that decides whether an action or stack runs. Conditions read zones, never an axis range of their own (EDGE_CASES C3). |
| hysteresis | A small margin so a condition doesn't flicker when a value sits on a boundary. |
| handover ease | The short smoothing when an axis output switches from one mapping to another. |
| notification overlay | Our click-through, always-on-top window showing short notifications over a borderless / windowed game. |
| LED sequence | Timed LED steps, e.g. "blink red 4 s, then green" (landing gear). |
| LED board (Virpil) | Where a Virpil LED sits: `onboard` (the device itself), `slave` (a device chained to it: on a Virpil stick the base is the master, with no LEDs, and the grip's LEDs are on `slave`), `addon`, `extra`. An LED is written `board:number`, e.g. `onboard:5`, numbered as in Virpil's LED tool. |
| LED report | The 37-38 byte HID feature report (ID 2) that sets Virpil LEDs; one report sets any number of LEDs of one board. |
| LED canvas | The screen where a device's LEDs are placed, named, grouped and colored per mode (DESIGN.md "The LED canvas"). |
| LED layout | A device's picture of its LEDs on the canvas: each LED's place, name and group. It belongs to the device (in `bindings.toml`), the same in every profile; a profile may make its own copy of the groups (DESIGN.md "The LED canvas"). |
| LED group | Named LEDs of one device, a target like an LED (a mode's color, an LED action); an LED's own setting beats its group's. |
| baseline / "All profiles" layer | The color of each LED when nothing else sets it, per device, shared by every profile (`led baseline`); on the canvas, the layer under Default. |
| brightness | Two things. **The cockpit's**: one level, 1 to 10, for every device that can follow ([DESIGN.md "Brightness"](DESIGN.md#brightness-one-level-for-the-cockpit)). **A color's**, in the picker: full, medium or dim, kept under any level. |
| Find my LEDs | The canvas's helper: lights a device's LED addresses 7 at a time so the user places the real ones. |
| app signal | A top LED layer the app shows while a state lasts, e.g. axes held (Ctrl+Shift+A): all LEDs orange, slow blink. |
| trace / launch trace | Our diagnostic that logs processes and foreground windows while a game starts. |
| good citizen rule | Our security rule: no input hooks, no injection, no memory reading, never admin. |
| brief dropout | A device offline for less than 9 s (a VPC save, a USB hiccup): its outputs neutral, every state kept (D15). |
| gone | A device offline for 9 s or more: what its inputs drive resets, with a red flag (D15). |
| red flag | A notice important enough to reach the game: a device dropping out, back or gone, another profile, a crash, vJoy failing. Today a sound in game (Windows' own) and a line in `run`; later the overlay and LEDs too. |
| notice | One thing the engine tells the user (a device offline, a mode change…), as typed data, not a sentence: the CLI words it in English, the GUI will word it from its translation files. Each has a severity (red flag, warning, info). |
| notifier | `sidestick notifier`, a second `SideStick.exe` that `run` starts for the sounds (later the overlay): it outlives a crash of `run` and says it. |
| telemetry add-on | Being built (IDEAS.md "Game readers: the shape"): a separate exe for one game (Star Citizen's telemetry, MSFS through SimConnect…), talking to `run` over a local pipe; it shows as a game device on home (its values and states as inputs) and offers game commands. A crash in it never stops the remapping. Our own second exe is the notifier. |
| signed list (of add-ons) | The file SideStick will download to know which add-ons exist: each one's version, its zip's address, size and fingerprint, signed with our secret key and checked with the public key SideStick carries (IDEAS.md "The add-ons list in Settings"). |
| signed file (SideStick's own) | The same for SideStick itself: the version that's out, its zip and what's new in it (DESIGN.md "Settings", Updates). |
| update pill | "Update to 0.9.2" in blue in the title bar: a newer SideStick is out. A click opens what's new in it. |
| practice server | A small web server of ours that plays our site for the add-ons' downloads (`tools/addons-practice.py` on a PC or a Raspberry Pi), good or misbehaving on demand. Only a test build (`--features practice`) reads it. |
| new add-on (in the list) | One the signed list names and this SideStick doesn't know: its name, a line and "Get SideStick…", nothing to download (`[[new]]`, `addons/new.toml`). |
| fingerprint (of a zip) | Its SHA-256: 64 characters made from its bytes, another number altogether if a single byte changes. Not a device's fingerprint. |
| game device | A game's telemetry as the engine sees it: a device of a third family, neither plugged in nor the profile's zones and merges; one per add-on, its ID made from the add-on's signature (`DeviceId::game`), told from the ID alone. In the file its inputs go by name: `{ game = "star-citizen", value = "hull" }`, `{ game = "star-citizen", state = "gear", is = "deployed" }`, a number in a unit `{ game = "msfs", number = "airspeed" }` (read through zones typed in its unit). A heartbeat lost is a dropout (the 9 s grace); "game closed" is gone at once (M15). |
| game value | A game input with bounds (hull %), read as an axis (zones, conditions through a zone) but never sent to vJoy, so not one of vJoy's eight axes: `Control::Value(n)`, numbered by the profile (no 8-axis limit for the telemetry). A state's value (gear deployed) is a button. |
| game output, game command | A game's command or settable value picked as an output, beside vJoy's, under the add-on's short name ("MSFS" in the output menu) (IDEAS.md "Output to the game: the planning pass"). "Game command" for the action, "game output" for where it goes. |
| one-shot, while held, holdable | How the add-on marks a game command in its list: a one-shot is sent once; "while held" is repeated at the game's rate until the release (MSFS's brakes); "holdable" is the game's own start and stop, sent on the press and the release. |
| encoder to axis | An axis SideStick keeps itself, moved by steps: an encoder's clicks or two buttons (`[[stepped_axis]]`, "stepped axis" in the code; DESIGN.md "Encoder to axis"; the parked trim of EDGE_CASES T5, T6 widened). On a game output a click is just a step sent to the game. |
| set an axis | A button putting an axis moved by steps at a place, -100 to 100 %: an action of its own or a cycle's row (DESIGN.md "Set an axis", to build). |
| saturation | The point of an axis's stroke where its output is full, moved while flying by another axis (a knob): up, full comes earlier; down, the full stroke gives less. An action in the axis's stack, beside its curve (Star Citizen's word; DESIGN.md "Saturation"). |
| trim | An offset on an axis's output, moved while flying by another axis (a knob): the stick let go no longer gives 0. An action in the axis's stack, after its curve and its saturation (DESIGN.md "Trim"). |
| built-in screen | The key a saturation or a trim shows its real amount on ("Strength +12 %"), picked in its own window. A saturation's belongs to its preset (DESIGN.md "A built-in screen"). |
| Screen action | An action in any input's stack that shows that input on a device's screen (the Loupedeck's touch keys and its strips' three parts): its value or a text, as long as its stack runs. One per key in each mode. On a key its LED is built in, the whole square behind the words (DESIGN.md "The Screen action"). |
| Look | How a key shows its Screen: Text, Icon, Number, Ring, Dial, Bar or Graph (DESIGN.md "The Screen action", point 11). |
| This key | An LED target. In a Screen's light, the key it shows on, whichever it is; in any other light, its input's own: a Loupedeck's touch key's or round button's (DESIGN.md "The Screen action", point 8; EDGE_CASES G29). |
| Background, Data, Ring | A touch key's three parts, an LED each: the whole square behind the words, the number, a frame around the key. In a file `key:9`, `key:9:data` and `key:9:ring`; on "This key", `this_key = true`, `"data"` and `"ring"` (DESIGN.md "The Screen action", point 8). |
| cue | The sound a red flag plays: lost, back, alert, profile (Windows' "Device Disconnect", "Device Connect", "Critical Stop", "Notification"). |
| in game | For notifications: the profile's linked game is in front, or the profile is linked to no game. Only then do red flags play their sound. |
| settings.toml | The app-wide settings file (`%APPDATA%\SideStick\settings.toml`), optional: notification sounds on / off, the GUI's scale. |
| thinking | How long the profile logic takes for one update (`run --stats`, session log). Budget: under 0.5 ms. Since the step skip it counts the skipped updates too (a compare), so its average falls while the devices rest. |
| step skip | An update where nothing changed (same inputs, nothing due, nothing touched the engine) keeps the last outputs instead of running the profile logic again: a compare instead of a step (`StepGate`, DESIGN.md "The step skip"). `run --stats` shows `skip N %`. |
| update → vJoy | How long from the start of an update (a device signaled data) to vJoy written. Leaves out the delay before it, from the device sending to DirectInput waking us, which software can't see. Budget: under 2 ms. |
| home | The GUI's main view, the profile view: profile picker, Games line, one card per device, Switch on / off (DESIGN.md "GUI", use case 3). The other view is the device view, where stacks are edited. |
| go / no-go | The check before Switch on (DESIGN.md "GUI", use case 1): refuse what can't work (no vJoy, no device), "Switch on anyway" for a required device missing, a warning for an optional one. `sidestick_core::go`. |
| view-model | `sidestick_gui::model`: what the GUI shows (`EngineView`, `HomeView`) and asks (`Command`), handed over without locks (`arc-swap`), so the GUI never makes the engine wait. |
| toast | A notification popping up bottom left in the GUI for a few seconds, then joining the notifications column (the bell). |
| device map | What the start's full look finds, in memory: each bound device's reading address and LED address. Everything after reads it, none asks Windows again (DESIGN.md "The device map"). |
| the look (the start's look) | The check at the start (devices, drivers, HidHide, the profile) that makes the device map, taking its time behind the waiter. |
| checkup | The doctor's last row: on demand, Off only, the deep probes (DirectInput timing, report rates, a vJoy write and read-back) and each unit's baselines for live health. Not the light check, not the setup findings (calibration, LEDs). |
| backdoor | The device map's own thread, off every path: Windows' device notifications and the 10 s safety listing, to add a device plugged in late or find one that moved. The only one listing devices. |
| the waiter | What the window shows while the start's look runs: a turbine gauge winding up as the real steps land (sketch `docs/gui/spool-up.html`). |
| the strip (our own title bar) | The window's top line drawn by us instead of Windows' frame: the name, the cog, "?", Report, the version, the window buttons (DESIGN.md "Our own title bar"). |
| the big overlay | The dialog the cog and "?" open, using the whole window: three tabs, Settings, App signals and Tutorials (F1 to F3). Not a mode overlay nor the notification overlay. |
| status row | A row of a list, one per thing checked (the doctor's groups; later the waiter's steps): its level's sign (a gray ring while it waits, a spinner while it runs), a name, a short state, a badge when there's something to see. A style guide piece (`theme::StatusRow`). |
| badge | A short word on a faint tint of its level's color, at the right of a status row ("Fix", "Review"): something to see there. Never alone in a sentence, never "OK". |
| tray / the dot | The dot by the clock, always there while the app runs: gray while Off, green while On, or the worst problem's color. A click opens the window; it has its own thread, so it stays through a window crash. Our nickname only: the app's words say `{tray_icon}` ("the tray icon", `app.tray_icon` in `en.toml`). |
| quit question | Asked by the window's ✕ while On (or switching on): Go to the tray (the default), Quit or Cancel. Off, the ✕ quits at once; a Windows shutdown never asks. |
| Hold inputs | Ctrl+Shift+A while On: every axis stays where it is, so you can let go of the stick and edit; the same keys again and the axes ease back to your hands. |
| Edge here | In a zone's panel while inputs are held: moves the whole zone, its nearest edge on the held spot. |
| live output | The `((•))` window showing what the game gets: one card per vJoy device, its axes, buttons and hats. |
| LED preset / macro preset | An LED action's steps or a macro, named and PC-wide, one file each in the presets folder (`leds\`, `macros\`), linked by its ID. **Edit for all N buttons** or **Detach**; one that isn't on this PC leaves its buttons dark / doing nothing. |
| faint value | A value shown faint follows the app's default and isn't stored; type one to make it the step's own (DESIGN.md "Faint or own values"). |
| live health | Watching the devices while On for what the calibration didn't show (DESIGN.md "Live health, its first case"): watch for free, detect, propose, treat on a yes. Its first and only case so far: spikes. |
| spike | One reading far off (30 % of the travel or more), straight back the next (within 10 %), the device's other axes still: no hand does that. "Filter spikes" holds a big jump until the device's next report. EDGE_CASES H17. |
| tick | A device's speed: one over the report rate its calibration measured (2 ms on a Virpil), not its change rate (a still Virpil reports twice a second). EDGE_CASES H18. |
| stethoscope | The small icon at a device card's bottom right, its color the device's health (gray no baseline, crossed out ignored, green, yellow); a click opens the device's file. Also in the doctor's window. |
| cog | The card's menu: the device's setup (Calibration…, Set up LEDs, Ignore this device). |
| device's file | The floating stack of cards the stethoscope opens: each issue (issue, treatment, supposed cause, permanent fix, its three-way switch), "Now", the history of the last 10 On sessions, "Ignore its health". Kept in `health.toml`. |
| "Ignore its health" / "Ignore this device" | Two different things: the first (the file's foot) stops live health's checks on that device, the device still used; the second (the cog, H14) drops the device from the app entirely. |
| fake spikes | `SIDESTICK_FAKE_SPIKES=ry`, dev builds only: a spike every 4 s on that axis of every watched device, to test the notice and the file (COMMANDS.md). |
| fake unknown LEDs | `SIDESTICK_FAKE_UNKNOWN_LEDS=1`, dev builds only: every device without LEDs we drive counts as an unknown LED model, to see "Modes, the tree"'s last tip name it (COMMANDS.md). |
