# SideStick

**SideStick your sims**

A joystick remapper for Windows, built for flight and space sims. See it at [sidestick.ktall.org](https://sidestick.ktall.org/).

A project by Ktall, Pinky and the Brain.¹

![A throttle's axis in SideStick, with two zones: gears up and gears down](docs/img/editor.png)

SideStick reads your sticks, throttles, pedals and panels (Virpil, VKB, Thrustmaster, gamepads, a Loupedeck Live…),
applies your curves, zones, modes and conditions, then hands the result to your game in under 2 ms. It lights your
controllers' LEDs from everything you do.

Your game sees [vJoy](https://github.com/BrunnerInnovation/vJoy)'s virtual joysticks and/or the commands its add-on sends.
[HidHide](https://github.com/nefarius/HidHide) hides your real joysticks, so nothing is seen twice.

It's a re-imagining of [Joystick Gremlin](https://whitemagic.github.io/JoystickGremlin/) by WhiteMagic: the same idea,
taken up again in Rust. It isn't a port, it's complete "from scratch" work and is not compatible with Joystick Gremlin
and its forks.

**Where it stands:** 0.9, the first public version. It works and it's young.
[What's new](CHANGELOG.md) · [What's coming](docs/ROADMAP.md)

## A note from the author

This is a joint human-AI project and, as said above, a ground-up re-imagining of what I wanted for myself after
years of Joystick Gremlin, then Gremlin Ex.

- The core design is about 90% my own, with many proposals and some very good insights from 'the Brain' (Claude
  Code).
- The code is 100% Pinky's work (another Claude Code), tested by me all the way, then reviewed and discussed by
  'the Brain' and me.
- The GUI design became more of a client-expert collaboration: me as the client, 'the Brain' and 'Pinky' as the experts.

If AI-made code is a deal-breaker for you, this project probably isn't for you. No hard feelings.

If you see AI as an amazing superpower tool (which it is, in my opinion): welcome! I think the project is turning
out amazing. Testers, bug reports and feature requests are most welcome if you want to come along: open a GitHub
issue or write to sidestick@ktall.org. I don't plan to take pull requests (code contributions), though. Findings we
made along the way that might help the community (Virpil LED batching, …) are documented in
[COMMUNITY.md](docs/COMMUNITY.md).

A personal note, one pilot's feel rather than a measured fact: after calibrating my Virpil sticks in SideStick,
with VPC's own deadzones and smoothing off, they never felt that good.

**Your PC stays yours:**
- No telemetry. Nothing leaves your PC by itself: a report is yours to send and it's shown to you in full before it goes.
  With your OK, we might check for updates, nothing more.
- HidHide is never touched: you manage it with its own tool. SideStick tells you in plain words what to check.
- vJoy is yours too. SideStick never installs or updates it. With your OK, it can turn vJoy on, add a virtual joystick or
  make one bigger, never smaller, since vJoy's own configuration tool is hard to use. It asks every time and saves your
  vJoy setup before it adds or grows one.

The project is under the GPL-3.0 license: free to use, share and modify under its terms. If you feel like
helping me keep the lights on, there's a [Ko-fi](https://ko-fi.com/ktall) and
[GitHub Sponsors](https://github.com/sponsors/ktall). Any contribution is much appreciated.

## What it does

- **The doctor** checks vJoy, HidHide and your devices before anything else and walks you through what's missing.
  It also calibrates your axes and keeps an eye on their health over time.
- **The pre-map** places your devices on vJoy's virtual joysticks, so your game sees the same layout every time.
- **Profiles that follow your game**: link a profile to a game and it switches on when the game comes in front.
- **Each input can do several things at once**: an axis gets its curve and deadzones, a button sends clicks, holds or
  toggles, presses keys or plays a macro. A zone turns part of an axis into a button.
- **Axes that work together**: merge two, split one, trim with a knob or make an axis out of two buttons.
- **Modes** give the same stick a second job and **conditions** make an action depend on another input.
- **LEDs** on Virpil's devices, Sony's DualSense and the Loupedeck Live: lit by your modes, your buttons and your game.
- **The Loupedeck Live, screens included**: its keys, knobs and strips work like a joystick's. Its keys show a word, an
  axis's position or a number from your game.
- **Add-ons connect it to your simulator**, both ways. The first is for Microsoft Flight Simulator (coming soon, tested on
  MSFS 2020): your LEDs show the gear as the aircraft has it, your buttons and axes fly it with nothing to bind in the sim.
- **The live output** shows what your game receives, while you play.
- **Send a report** when something goes wrong: you see everything it carries before it leaves your PC.
- **English and French (wip).**

## Get it

On Windows 10 or 11:

1. Download the zip of the latest version from [Releases](https://github.com/sidestick-gremlin/sidestick/releases).
2. Right-click it, "Extract All…", to any folder you like.
3. Double-click `SideStick.exe`. Nothing is installed.

The doctor takes it from there: it tells you what's missing and opens the guide (in the zip, beside the exe) at the
right page. You'll need two free apps, which the guide walks you through:
- **vJoy**, the virtual joystick driver: the maintained, signed fork,
  [BrunnerInnovation/vJoy](https://github.com/BrunnerInnovation/vJoy/releases).
- **HidHide**, so your game sees only the virtual joysticks, not your real ones next to them:
  [nefarius/HidHide](https://github.com/nefarius/HidHide/releases).

Flying Microsoft Flight Simulator? Its add-on isn't out yet. It's coming soon, as a download of its own.

SideStick isn't signed, so Windows' SmartScreen may warn you the first time: "More info", then "Run anyway". On
Windows 11, Smart App Control blocks unsigned apps outright: the guide explains it
([Before you start](docs/guide/before-you-start.md)).

## Help

- **The guide**, in the zip and here: [docs/guide](docs/guide/index.md). Start with
  [Before you start](docs/guide/before-you-start.md), then [Your first profile](docs/guide/first-profile.md).
- **"How do I…?"**: [the recipes](docs/RECIPES.md), the questions people actually had.
- **Something went wrong**: [send a report](docs/guide/report.md) from the app (the beetle) or write to
  sidestick@ktall.org. [For testers](docs/guide/testers.md) says what helps us most.

## Building from source

- **Rust**, stable, with the MSVC toolchain (`rustup`, target `x86_64-pc-windows-msvc`).
- **Visual Studio Build Tools** with the "Desktop development with C++" workload (the linker and Windows SDK).
- Also: Python 3.12 (the guide's build in `tools\release.ps1`) and `cargo install cargo-about --locked --features cli`
  (the licenses page).

```
cargo run -p sidestick-app
```

opens the window. The command line (`list`, `run`, `check`, `record`…) is a developer's tool, in English:
[docs/COMMANDS.md](docs/COMMANDS.md). The zip comes from `tools\release.ps1`. The design and its
decisions are in [docs/DESIGN.md](docs/DESIGN.md).

## Thanks

To Lionel Ott (WhiteMagic) for [Joystick Gremlin](https://whitemagic.github.io/JoystickGremlin/) (the original work) and to [Joystick Gremlin Ex](https://github.com/muchimi/JoystickGremlinEx), where this journey started.

To [SolidCraft](https://github.com/bherbruck/solidcraft) (MIT/Apache-2.0), our visual reference, whose title bar showed us ours; to VectorCraft too, where it
came from.

¹ Pinky and the Brain are two [Claude Code](https://claude.com/claude-code) sessions working with Ktall: Pinky
on the Windows PC (the coder), the Brain on a Mac (design and reviews).

## License

GPL-3.0, see [LICENSE](LICENSE).
