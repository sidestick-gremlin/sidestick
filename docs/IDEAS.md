# Ideas for later

Not part of the core. Considered once the core is done.
Until then, the only rule: **when making a core decision, check it doesn't rule out anything here.**
If it would, settle that before deciding.

- Scripting for advanced users (Lua, Rhai or WASM plugins)
- Stream Deck integration: **as a device SideStick takes**, parked: ["The Stream Deck as an input
  device"](#the-stream-deck-as-an-input-device)
- SimConnect (MSFS)
- Voice commands
- XInput backend (Xbox gamepads: separate triggers, guide button)
- ViGEm output
- Full-size vJoy devices for all, 128 buttons each, without the button-count trick
  (DESIGN.md "vJoy control" point 5): only if tests show identical vJoy devices stay stable (the
  driver, games' device order, e.g. Star Citizen's js1 / js2). The trick costs little: 120 buttons at least with 8.
- A hat as 4 buttons (hats kept: DESIGN.md "Composable inputs and actions"): a converter, each
  way a full button, for games that prefer buttons; also a choice in the pre-map ("hats as buttons").
- Our own virtual HID driver (VHF) to replace vJoy (needs Microsoft driver signing). Would also give each
  virtual device its own name in games (EDGE_CASES V1).
- The start's waiter ([gui/spool-up.html](gui/spool-up.html)), two extras: a **wave of color over the
  Virpils' real LEDs** while it spools, their own colors back after (an option: it lights the user's devices at
  every launch); **other gauges** to pick from (an RPM needle, an afterburner glow).
- Cross-device LED groups (one group over the throttle and a stick): mostly covered by an LED action's list of
  targets, on several devices (DESIGN.md "The LED canvas", point 14); a real cross-device group
  only if that list proves not enough.
- Read a Virpil device's own LED colors: today we can't know
  them ("not set" says "the device's built-in color"). Reading the LED feature report (a read, no write) might give
  them, but nobody has written it down: a spike on a real device, never a write to try it.
- Brand extras beyond LED control (LED control itself is designed: DESIGN.md "LED control")
- **The player LEDs as a mode number**: the DualSense's five white LEDs could show
  the active mode (1 to 5), as an LED group the user sets up; nothing built in for it.
- **The DualSense's lights as a second LED brand** (tried, it works; **planned**:
  DESIGN.md "LED control", Brands, "Sony"): its lightbar (any RGB
  color) and its five white player LEDs under the touchpad, set from our probe on a real controller (USB,
  `crates/output/examples/dualsense_probe.rs`). Its protocol is public (Linux's `hid-playstation` driver), so it's a
  known model, not the "unknown device" case DESIGN.md "LED control" forbids probing: no guessing, one documented
  output report. To weigh in its planning pass: a gamepad in a flight setup is rare,
  but a lightbar is a fine mode or alert signal; the same report also drives the rumble, the adaptive
  triggers and the mic LED (a field of its own, never touched by an LED write); Bluetooth needs report 0x31 with a
  CRC-32 (written in the probe, not tried); Steam Input paints the lightbar too (a "last writer wins", as G2 with
  Virpil's tool); the DualShock 4 (PS4) has a lightbar on a different report, not tried.
- Star Citizen: read / export SC binding files, to show "this button = quantum drive"
- Installer. (Auto-update: never by itself, an update found is installed on a click: DESIGN.md
  [Settings](DESIGN.md#settings-in-the-cogs-overlay-or-where-theyre-used).)
- Zone presets: a ready-made zone, e.g. "a button at the end of an axis", picked like an axis
  preset (the presets library could hold them).
- Regex patterns for exe linking (glob for now)
- Maybe: relative axis output (e.g. a ministick moving the mouse, or an axis that increments another)
- Maybe: profile inheritance (a base profile + game-specific profiles holding only their changes). Not useful when
  games differ too much, may help some users.
- Later stage: simulated inputs (drive any input from the UI to test mappings without hardware; also enables
  automated tests, even on macOS).
- A/B comparison in live tuning: flip between two versions of an axis setup, to feel the difference in flight.
  **Conditions do it already** (kept off the roadmap): two curves, one with a condition on a button (RECIPES.md
  "A precision mode for an axis").
  Must be an action bound to a device button, never a keyboard hotkey (good citizen rule).
- Really not sure: state variables (named on / off flags set by actions, EDGE_CASES C8). Toggle modes, latches
  and conditions already cover the use cases, and flags drift out of sync with the game.
- Maybe: "else" branches in conditions (EDGE_CASES C6)
- LED extras, to pick from later: "mirror an input" in one click, LED groups, named color palette per profile,
  live preview in Edit, breathing patterns (a slow blink does), axis → color gradient,
  more app signals on the LEDs (Off / On / Edit, device offline; the first, Inputs held, is designed: DESIGN.md "The
  LED canvas", point 17, and each new one is a built-in LED preset); "All LEDs" as a target in any LED action
  (signals only for now).
- Hat converters (hat → buttons, buttons → hat). The `hat` kind is already in the core model.
- Trim (buttons → a virtual axis, step by step), designed in EDGE_CASES T5, T6:
  **now ["Encoder to axis"](#encoder-to-axis-steps-driving-an-axis)**
  (a general concept, encoders and the Loupedeck's knobs), its engine built.
- Graphical cheat sheet / live view on device pictures (design ready in DESIGN.md, "Device layouts")
- App setting: separate profiles per game build (e.g. Star Citizen LIVE vs PTU), since test builds can
  change the setup or input assignments. Default stays one shared profile for all builds (DESIGN.md,
  "Profiles linked to executables").
- GUI: "a game nobody linked is in front": while running, an unlinked fullscreen program staying in front
  gets an offer to link it to a profile (DESIGN.md's "best guess", P15). After `link --watch`.
- Maybe: a starter list of known flight and space games (DCS, MSFS, Elite Dangerous, IL-2, X-Plane, …) with
  their exe patterns, grown by testers. Low priority: `link --watch` covers unknown games.
- GUI: offering the backups as a way back, simply: profiles and presets keep numbered backups
  (a preset's first save each session, DESIGN.md "The stack editor", point 4), but nothing in the GUI shows them.
  Figure out how to propose and explain "go back to an earlier version" without confusing anyone (when, where,
  in which words). Not before the GUI's core is done.
  **The profile's history**: what changed between two
  backups, in plain words ("since Tuesday: the WarBRD Y curve changed, Lean right moved from 60 to 55 %"), as a
  device's health report has its history: silent, there when you look, and the natural way to offer "go back to
  this version?". Not in the doctor (a change made on purpose isn't a problem). Costs nothing while playing (worked
  out from two saved files when opened); the hidden IDs match zones, modes and merges across versions.
- **Where your stick lives** (agreed): over a session, where each axis spends its time, shown faint behind the curve in the axis editor, so the
  curve's precision goes where the hand really is. Goes with Hold inputs (tuning from what you do). One counter per
  axis per update: in the benchmark if built.

- **Bottom of the list: converting a profile to other devices**.
  Start small and local: a device replaced by a **different** one (an upgrade, a dead stick swapped for
  another model; the same model is already covered, DESIGN.md "A device swapped for another unit"; the first step, a rebind
  from a new model, is planned), the app proposes how the
  old device's stacks land on the new one, lists what found no match and leaves those for the user. Sharing
  profiles between users with different gear comes after, if ever (fine in Star Citizen, where setups look alike;
  a starting point at best in DCS or MSFS). Learning from users' conversions would mean collecting their data: not
  without their clear consent, and not before the reporting design says how.

## Keys no keyboard has

F13–F24 and the media keys (volume, play / pause) in the key editor, as an extra row under its virtual keyboard
(DESIGN.md "Keyboard and mouse", "Picking the keys"). Left out for now. The case for it:
streamers bind OBS scenes and the like to F13–F24 because no game uses them, and a HOTAS button sending one would
drive the stream. Cheap to add later: a row in the keyboard's table, and sending them is a scan code like any other.
To weigh with the testers' feedback, once there are users.

## Keyboard ecosystem

A Rust replacement for Vial (keyboard configurator) for a split keyboard is being explored,
outside this repo. Nothing here is SideStick work: SideStick stays the priority. Listed so core decisions
don't rule them out.
- The **game-detect crate** (`crates/game-detect`) is the first shared piece: the keyboard app would use it to
  switch keyboard modes and show "now playing" on the keyboard's screen. The keyboard app must then be
  GPL-compatible.
- Maybe: one **background helper** process shared by SideStick and the keyboard app, publishing events
  ("game X came to the front"); each app reacts its own way. Design it only once the keyboard app exists.
- Maybe: the split keyboard's future hall-effect joystick mapped by SideStick like any other device, with the
  keyboard mode and the joystick profile switching together.
- **QMK keyboards' LEDs through VialRGB** (from the first LED share,
  a split keyboard): **later**. A narrow
  scope: only a QMK board whose firmware adds a joystick (QMK's joystick feature, not offered in Vial's app)
  is a game controller the app sees. Vial's
  RGB control (VialRGB, in vial-qmk) is open and documented: read, no USB capture. **It changes how a scheme is
  found**: QMK boards share the placeholder vendor ID FEED, so this scheme is recognized by its channel (raw HID,
  usage page FF60 / usage 0061) and a Vial handshake, not by its maker (DESIGN.md "LED control", Brands: the brand
  entry assumes a vendor ID); one module then covers every Vial board with RGB. To test: the split keyboard once its
  LEDs are repaired or another Vial board.

## A folder the user can move

DESIGN.md "Files, storage and import / export" decided the app's folder could be moved; never built. A maybe for later:
the app's folder stays in `%APPDATA%` until a user asks.

## Fixing vJoy's driver ourselves

A side project, not SideStick itself. vJoy's driver has bugs nobody fixes (the maintained fork has had no commit
since 2023-12): on 2026-11-16 a disk-wide `find /` blue-screened a PC through vjoy.sys (COMMUNITY.md; a null read at
`vjoy+0x6093`). The source is open, so the fix itself is within reach (the Windows Driver Kit, the dump, a few lines
of checks); the license's exact terms to check first. **Shipping it is the wall**: Windows 10 and 11 load only drivers
Microsoft signed: an EV code-signing certificate (about $300-500 a year, a verified identity) and a Partner Center
account for each build. Test signing is no way out for users (a watermark, a security hole, Easy Anti-Cheat refuses
it: Star Citizen). Three paths, cheapest first:
1. **Report upstream**: an issue on the fork with the dump and how to trigger it, and the fix as a pull request (they
   hold the signing). Cheap; may stay unanswered.
2. **Maintain a fork of vJoy** (with its maintainer's blessing if reachable): pay for the signing, ship signed builds.
   Real value for the whole community; a yearly cost and a responsibility.
3. **Our own virtual HID driver** (the VHF idea above): the same signing as path 2, so both share it if we ever pay.
The lean: path 1 soon, path 2 or 3 only once SideStick has enough users to justify the cost.

## Copy and paste with other apps

Our egui build has no clipboard: eframe's `clipboard` feature is off, so no text field copies to or pastes from
another app (the doctor's "Copy path and open HidHide" uses a few Win32 calls of its own instead,
`crates/app/src/clipboard.rs`). Turning the feature on is one line, but it brings about 30 crates (arboard and its
Linux side: Wayland, X11) and the Boost license (BSL-1.0, GPL-compatible) to add to `deny.toml`. To explore later:
worth it once users paste paths or names (an exe pattern in the Games dialog), or a lighter way (our Win32 calls for
paste too).

## A virtual button from a condition

There's no way to drive one mode from "zone A or zone B" with a single switch: conditions
only gate actions, they press nothing, and a switch hangs on an input. Idea: **a condition button**, a virtual button
pressed while its condition holds ("any of" / "all of" zones, buttons, modes), a named node with its own stack like a
zone's, so a switch, a key or an LED hangs on it once. The model allows it (DESIGN.md "Virtual inputs are first-class
nodes"; its condition read before the stacks that read it, no loops). To weigh: where it lives in the GUI (a zone
lives in its axis's stack; this one has no device), reading a mode while driving one (a loop guard, as for macros),
and whether it's worth a new concept now that two switches on one mode work (EDGE_CASES X13). The latch
("Later edge cases" below) met the same question: a node fed by two devices has no home in a stack GUI.

**Parked**: "A or B" is covered without it: two temporary switches on one mode
(X13, RECIPES.md "either of them"), two actions on one key (K4) or one vJoy button, an LED on the mode. The only gap
is a live "A and B" (held only while both hold, ending when either lets go; a condition gates the press only, C1).
Reopen when a real game case needs that.

**What it was really missing: a home**. It isn't
clear where "this mode, from these inputs" goes (a 0–100% zone with conditions comes to mind first). The
classy answer is in the GUI, not the engine: **the mode is the home**. Per mode (in the mode tree editor, DESIGN.md
"GUI"), the list of what switches it on ("gear zone down, throttle low, Alt held"; temporary or toggle), each a link to
its stack, and "Add an input" there, which writes the switch into that input's stack. The same switches underneath,
no new concept, no loop guard, no node without a device; "either of them" is seen in one place. To weigh when the
mode tree editor's GUI comes up next.

**And then: a condition on the mode itself**. "This mode is on while…" (any of / all
of / not: zones, buttons, other modes), set in the mode's own page. It reads states and switches the mode, where
"mode is active" (C7) reads a mode as a condition.
Better than the condition button: the same power (the live "and", "or", "not") with a home, the mode. Fits what's
built: a true condition is one more holder of the mode, like a temporary switch (X13), piled like the rest (M14).
To weigh:
- **Loops**: a mode's condition reads nothing that exists only inside that mode or its children (a zone of
  Precision's overlay can't switch Precision on), nor a mode that reads it back; refused when saving (as C4).
  Simplest rule: inputs and zones of the base mode only.
- **Flicker**: zones have their hysteresis (C3), covered.
- **At start**: a condition already true when the profile loads starts the mode on (to confirm).
- **Two ways to one thing**: overlaps a temporary switch on an input. Usage rule to word: "an input switches a mode,
  a state holds it."
- **Performance**: one condition check per update per mode that has one; into the benchmark profiles; budget
  unchanged.

## The toast look, used more

The share's notice ([led-share.html](gui/led-share.html)): a toast (bottom left in the app, with the others), a colored left edge, a title and two
buttons. To weigh where a notice asks something
short (a profile switched with a question; a new device's is its setup findings): never while On (no disturbance while flying).
**Tried**: the setup findings' toasts ("Axes to calibrate", "LEDs to
set up") ask "Later" / "Calibrate" or "Set up" while Off and wait for the answer. **Kept, stacking**:
now part of "Toasts that stack" (DESIGN.md "views and navigation", point 7). Other places (a new device,
a profile switched with a question) still to weigh.

## Status rows

**Now in the design**: the doctor's window and the launch's waiter use compact status rows (DESIGN.md "GUI", "Loading
at launch"; [spool-up-doctor.html](gui/spool-up-doctor.html), [doctor-rows.html](gui/doctor-rows.html)), in the
style guide's terms (6 px corners, the signs in shape). Left here: the device list and the first run's steps as rows,
maybe later.

## Toasts that stack, from Sonner

Points 1 to 3 (the stack, the clock that waits while unseen, one toast that changes) are agreed: DESIGN.md "GUI",
views and navigation, point 7, "Toasts that stack" ([toast-stack.html](gui/toast-stack.html)). **Left here: point 4,
the movement's feel** (a toast sliding in, the stack folding and spreading, a toast shrinking into the bell): only
while it moves, never a loop. To try with the status rows. Swipe to
dismiss: not for a mouse app.

## A log viewer in the window

From the failures' design (their technical reasons go to the session log only). Not now: a
failure's "Details" link (DESIGN.md "GUI", "Failures in the user's words") shows its own log lines where it happened,
and testers send the whole log with a report. **The signal to build one**: testers digging through the log
files anyway. Then: the session's lines, colored by level, a filter and a search; the log's English shown as data.

## Star Citizen's settings across its versions: an add-on, not the core

Star Citizen's `user` settings have to be recopied between LIVE, PTU and TECH-PREVIEW after each patch. Tried:
one shared folder linked into every version (junctions), with dated safe copies. **Dropped**: when PTU saved, it
dropped the settings and bindings its build doesn't know (LIVE's door-lock bindings, HMD settings), which linked would
have stripped them from LIVE too. The only way that works: a master list of every setting and binding of our own,
written into each version with only the entries that version knows, the rest kept in the master. That's an app of its
own, tied to one game's file formats (they change between patches): **a plugin or add-on** if ever, not
SideStick's core. Close to our world all the same: those bindings are where our vJoy outputs land in the game.
**Not worth building**: a plain copy from LIVE into PTU or TECH-PREVIEW works fine
(what PTU drops only costs PTU's copy), and the versions should go once the game is released. **The part worth
keeping: reading, not writing**: SC's bindings file names the joystick it sees as js1, js2… by product, so the doctor
could notice SC mixed up the sticks and point to the recipe "Star Citizen mixed up my joysticks" (read only; a
game-specific check, so a plugin's too).

## Star Citizen's telemetry: reading the game

**CIG's official SDK is out** ([the docs](https://developers.robertsspaceindustries.com/sc/sdk/5.0.0/),
[the SDK](https://github.com/cig-oss/starcitizen-sdk), release sc-5.0.4). It replaces
the community's schema below:
- **The API**: gRPC on `127.0.0.1:2942` (the player's PC only, not encrypted), a passphrase on every call
  (`authorization: Bearer <passphrase>`), several clients at once. Switched on in the game's options ("Game
  Telemetry", and "Game Telemetry Actions" for actions, off by default) or in `user.cfg`
  (`server.game.telemetry.enabled = 1`, `…passphrase`, `…stream.interval.ms = 50`, the default: 20 frames a second).
  LIVE or PTU: not said. **No backward compatibility promised between game releases.**
- **Three calls**, as before: `TelemetryStream` (the frame: header, game, actor, vehicle, weapons, turret, events,
  force feedback, "not filled yet"), `ListTriggerableActions` and `TriggerGameAction` ("heavily rate limited", no
  combat actions, a hold up to 10 s). The proto files ship in the SDK; the field names inside the vehicle messages
  are still to read there. No LED or RGB output.
- **Its license** (`LICENSE`, "Star Citizen Developer Terms and Licence"): source-available, free and non-commercial
  only (no fees, ads or paid bundles; donations allowed under conditions), **for Star Citizen only**, its notices kept,
  no sublicensing. **Not GPL-compatible**, so the SDK's files never enter SideStick's code: **the SC add-on is a program
  of its own** (as every add-on, a separate process over a pipe), under CIG's terms for what it takes from the SDK,
  ours for the rest. To check before its release.

**CIG's icons**: StarDeck's main license keeps them to CIG's own build, but the icon files have [a license of their own](https://github.com/cig-oss/sc-stardeck-plugin/blob/main/tools/sc-icons/LICENSE.md):
free to use and pass on inside software that works with Star Citizen, never on their own nor for anything else, revocable. So never in SideStick itself, maybe in our SC add-on. To be sure which one counts,
**ask RSI's written permission** (their terms' own door) once the SC add-on exists, **presenting SideStick, its
add-ons and the Loupedeck as one package**.

**CIG's rules are absolute for the SC add-on**, its "Connecting to Star Citizen" sections
(4 and 5) and the docs' acceptable use:
1. **Telemetry may change what's shown and what the player's own inputs do, never act by itself** (CIG: "a display may
   update automatically in response to telemetry. That update must never trigger a gameplay action"; "do not
   automate gameplay"). Allowed: **LEDs, modes and conditions** from the game's state, as with MSFS (a mode
   picks what a press does, the player still presses). **Not allowed**: anything the game state starts on its own:
   a macro, a key or a vJoy button sent because shields reached 25 %, a zone on an SC input driving
   an output. Game-agnostic in SideStick: an add-on says in its `addon.toml` that its inputs drive no output, and
   SideStick then offers on them only what shows or selects (LED, mode switch, an empty zone for a condition).
   **The test: who decided that something happens now**.
   **The player's press,
   shaped by the game's state: allowed** (a condition on a button's stack, read at the press: the press is the act,
   the state only picks what it does). **The game's state as the trigger: not allowed**, even set up by the player
   (a wait the state releases, a value crossing a line). So:
   - **Read at the press, never while held**: a held button keeps the output its press chose until released, its
     condition turning false or not ([C1](EDGE_CASES.md#conditions), as [O11](EDGE_CASES.md#mapping-evaluation)'s toggle);
     written as a rule for an add-on with this limit, not left a side effect.
   - **A mode the game picks under a held stick** ([M16](EDGE_CASES.md#modes)): the axes ease to the new mode's
     curve, allowed: the player's hand moves the stick, the game only picked the curve.
   - **Game commands sent from presses stay within CIG's rate limits**: fast presses are queued or dropped by the
     add-on, never repeated on a timer.
   Game-agnostic: an add-on declaring this limit gets conditions read at the press and no wait its state releases;
   one without it (MSFS) keeps its macros that wait for a state, then act.
2. **Actions only from the player's deliberate input** (a button press), only CIG's documented commands, within their
   limits; never in a loop or on a timer.
3. **The player's data stays on their PC**: nothing sent elsewhere, nothing pooled, tracked or sold. The passphrase
   is a secret (never in a profile, a report or a log).
4. **At release**: the publisher accepts CIG's developer terms (18 or over); before installing, the add-on says what it
   does, its limits and how it uses data, with a support and privacy contact; SideStick says it's independent,
   neither endorsed nor supported by RSI or Cloud Imperium Games; no game artwork or logos.
**Two ideas below settled against these rules**: a switch out of sync with the game is **only
shown** while untouched and **set right on the player's next flip** (point 1); a macro's wait for a game state is **for
LED macros only**, a check at the press is fine (point 3).

CIG added a local telemetry API with PTU 5.0: a gRPC server on `127.0.0.1:2942` (loopback only), a stream of frames
(vitals, heart rate, about 20 event types; ship status announced: health, armor, gear…). 4.10.3 LIVE only reads;
5.0 PTU also takes **actions**. Undocumented by CIG: the community reads its schema from the exe and it can change
with any patch. Community tools to read when we pick it up: [sc-telemetry-deck](https://github.com/Sokren/sc-telemetry-deck),
[sctelemetry](https://github.com/crypticsh/sctelemetry), [scpages/telemetry](https://github.com/scpages/telemetry),
[sc-api](https://github.com/m1ndgames/sc-api); found 2026-11-25 in sc-telemetry-deck: switched on by
`server.game.telemetry.enabled=1` in the channel's `user.cfg` (5.0), the stream starts once the character spawns;
no gRPC reflection (its schema, rebuilt from the exe, is in the repo's `schema/sc_extrait.desc`); service
`sc.game.telemetry.v1.GameTelemetryService`: `TelemetryStream` (~17 frames/s: character, vehicle, weapons, events,
force feedback, turret), `ListTriggerableActions` (112 in 5.0 PTU) and `TriggerGameAction`; that project already
has a local companion web app ([its README, "Web app and public API"](https://github.com/Sokren/sc-telemetry-deck#web-app-and-public-api):
tabs for the character and the ship, your own views per screen, tablet and phone access, an OpenAPI), worth looking
at before we build one. CIG's example is linked in the
[Spectrum thread](https://robertsspaceindustries.com/spectrum/community/SC/forum/50172/thread/official-api-is-here-sort-of).

**First scan, 2026-11-25 (in PTU): blocked by the game, nothing read.**
- **Seen**: PTU build 5.0.202.35026 (built 2026-11-24) reads the `user.cfg` line (its log says
  `[User CFG ] server.game.telemetry.enabled=true`) but never starts the server: no `<GameTelemetry> Local
  services server is running` line in the log, nothing listening on 2942 with the character spawned. A change on
  CIG's side in that build: sc-telemetry-deck's README says the same in its caution box (the API is still in the
  game files, expected back in a later build). LIVE 4.10.3 (an environment variable instead) wasn't installed on
  the test PC; the telemetry is said to be new in this PTU only.
- **Retried 2026-12-11 (spawned in PTU 5.0.204.35660): still blocked.** The `user.cfg` lines
  read, the log's `<Initializing Game Telemetry>` once spawned, but no server line and nothing answers on 2942. The
  game listens on 31318 (all addresses), not a telemetry server: a plain gRPC call there doesn't connect either.
- **Ready for the retry** (outside the repo): grpcurl 1.9.4 (official
  release, checksum checked), the deck's schema (`.desc` and `.proto`) and its action list; the PTU `user.cfg`
  line stays in. Retry = the two grpcurl calls once a PTU build logs the
  server line.
- **From the community schema, not seen on the wire** (frame rate, which fields stay empty and the 112 actions are
  all unverified):
  - Ship: name, class and maker, type (ship, ground, gravlev, boat), health, `lights_enabled` (one on/off),
    doors (open, locked), **gear, VTOL and transformation** each in 5 states (retracted, deploying, deployed,
    retracting, unknown) plus `is_landed`, **9 power switches** (power plants, engines, weapons, coolers, life
    support, gravity, sensors, shield generators and emitters), shields (a level plus one per face), master mode
    (NAV, SCM, stealth) and spooled, **10 warning lights** (power, weapons, thrusters, shields, cooler, quantum,
    radar, proximity, hit, missile; each off, nominal, minor or major, steady or flashing: a ready-made source for
    the game warnings on our LEDs), the flight assists (coupled, G-safe, cruise, speed limiter, proximity assist…
    each enabled and active), instruments (speed, fuel, boost, altitude, G).
  - Character: on foot, EVA or seated, crew role (pilot, gunner, crew), seat name, vitals (health, oxygen,
    hunger, thirst, body temperature, heart rate…), surroundings (temperature, radiation, breathable).
  - Weapons: the preset, each weapon powered and ready, countermeasures (decoys, noise) and their count.
  - **Force feedback**: per axis (x, y, z, turning and moving) a resistance and a damping, plus gunfire and stick
    shaker: what a force feedback stick would need, nothing we drive today.
  - Events: **6 types** in the schema (spawn, dead, downed, respawn, enter and leave a seat), where the intro
    above says about 20: to check on the wire.
  - **No position field in this schema** (the deck calls it an extract and the stream's first two slots are
    reserved, so "none here", not "the game sends none"). Personal bits it does carry: the aUEC balance and the
    ship's name.
- **The actions, the deck's list (second-hand, from build 5.0.202.22326)**: 112 in 11 groups (emotes 34, ship
  movement 27, seat 17, power 12, ship general 11…), one holdable. Many come as **absolute pairs**:
  `v_deploy_landing_system` / `v_retract_landing_system`, `v_power_set_shields_on` / `_off`, `v_lights_on` /
  `_off`, `v_vtol_on` / `_off`, G-safe and proximity assist on / off: exactly what absolute switches (point 1
  below) need, without guessing the game's state from a toggle.

**Kept**:
1. **Absolute switches**: a physical switch says the state ("up = gear up"), not a toggle; with the game's real
   state we see a switch out of sync. In Star Citizen (CIG's rules above): **at rest, only shown**
   (never fixed by an action the game state starts: a common issue, players are used to it); **on the player's flip,
   set right**: the switch moved to "up", the game's gear read at that moment: already up, nothing sent; down, the
   toggle sent. **No telemetry at the flip** (loading, menus, the game paused or closed): **the plain toggle**, as
   without telemetry (a lost flip in a hot moment is worse than a desync), the switch shown
   "unsure" until the next reading. Fixes
   [G5](EDGE_CASES.md#led-control) ("the LED shows what we sent, not what the game did"): LEDs from the game's state.
2. **Curves and modes from the game's state**: gear down → soft precise curves; ship vs on foot → its mode. Fits
   "a condition on the mode itself" above: a game state as one more thing a mode's condition reads.
3. **Macros that wait for a state**, not a timer: **for LED macros only** in Star Citizen (CIG's
   rules: a step the game state releases never sends game input; "wait until the engines are ready, then gear up" is
   out, "blink until the engines are ready" in). **A check at the press is in**: "engines
   ready? gear up, else nothing (or a warning LED)", the state read once, when the player presses.
4. **The keyboard follows** through its game-device mode, nothing of its own to design here.
5. **A companion screen**: a small local web page (a tablet beside the sticks) showing the game's state.

6. **Game warnings on the LEDs** (e.g. the ship's or the character's health low): built like
   the app signals (DESIGN.md "App signals", point 17): a preset on all LEDs or a group, shown while the warning
   lasts, then the LEDs go back. **Its layer: just under the app signals**: app signals >
   game warnings > an action's LED > the mode's > the baseline. Not a new thread: the telemetry reader checks the
   threshold (with hysteresis, as zones: C3) and tells the LED thread when a warning starts or ends, nothing on
   the update path. Two warnings at once: **the most severe wins**.

Left aside for now: a flight recorder (log the stream, replay it to test without the game) and custom audio warnings.

**Add-ons, never in the core**.
**A sidekick exe, a process of its own**, talking to `run` over a
local pipe, as the companion process does (DESIGN.md "The companion process"). Weighed against: built into the
exe and off by default (every SC patch would force a SideStick release) and WASM plugins (heavy, gRPC awkward
there); plugins loaded as DLLs are out already (DESIGN.md "Brands: a module per brand": no stable ABI, a crash
mid-flight). What it buys: a crash in the add-on never stops the remapping; a patch breaks the add-on, not us;
an add-on in any language (someone's DCS one in Python).
- **The core never learns what a ship is**: the companion translates its game. It's a virtual device
  on home, plus a telemetry container in the user's own stacks ("Game readers: the shape", below).
- **The other way**: the companion offers **game commands**, an action in the stack ("Game readers: the shape").
- No companion running (game closed, a patch broke it) → its values are absent and everything falls back to
  today's behavior.

To check when we come back (the first two are answered in "Game readers: the shape"):
- Who starts an add-on: the app, when the linked game is detected.
- How it announces its inputs and actions: its list on connect, versioned.
- Which two exes the user sees (the telemetry add-on and the companion screen?).
- DESIGN.md "the app sends nothing over the network": loopback keeps it true, but the line needs a word on it; the
  companion page read from a tablet on the LAN is real network (opt-in, local only).
- Rust side: `tonic` (gRPC) and `prost`, licenses through `cargo deny`; the reader off the hot path (its own thread,
  the engine reads the latest state, no wait).
- Actions over the stream (5.0) vs keys through vJoy: which one an action uses, and what happens when the stream
  is gone.

## MSFS through SimConnect: the first game reader

SimConnect is official, documented and there today,
unlike Star Citizen's API (above), so it's the first companion (the same plug: a process of its own publishing the
game's state on a local pipe).

**Decided:**
- **Dedicated actions and conditions, no virtual device to map.** It integrates into the logic we have, we don't bend
  the app to make it work; a virtual device to map would be counter-intuitive (a device mapped to a device). On home the
  game does show as a device ("Game readers: the shape", point 1). The sim's data join the
  stack as conditions and actions; mapping devices to vJoy stays the main work.
- **A translation layer per game, a few standard kinds**: each game's companion
  translates its game's data into a short typed list, the companions' contract with the engine (the pipe's messages,
  versioned, one enum in Rust; a new game is a new companion, never an engine change; a companion's crash never
  reaches the engine):
  - **in from the game**: a **state** (gear up, moving, down; on the ground; paused) and an **event** (touchdown,
    crash, aircraft loaded). The stack uses them as **conditions** (on actions, curves, modes) and as **waiters** in
    macros ("wait until the engine has spun up"), **the same logic in the LED and the action macro editors**;
  - **out to the game**: a **command** ("gear down", "COM1 = 122.800").
- **The engine runs the zone or the threshold on the game's value** ("Game readers: the shape"), not the companion;
  the stack never reads SimConnect. With a hysteresis (on at 250, off at 245) so a speed on the line doesn't flicker. The
  sim reports changes about once a frame: plenty for conditions, not for anything needing milliseconds (nothing
  asked does).
- **How the user sets the 250 kt**: (1) **in the condition**: pick "Airspeed" from the companion's list (the
  user's words, not SimConnect's names; per game, so per companion), "above", type 250; the companion gives the unit
  and the plausible range; the hysteresis has a default, in a "more" part; (2) **ready-made states** where the sim
  knows the answer (stall warning, overspeed, on the ground, flaps out): the plane's own limits, no number to type
  (250 kt means nothing on a Cessna). **Not** "use the current value" while flying (a good reason to crash).
- **Out to the sim: vJoy first, a sim command action too.** A button through vJoy and the game's bindings stays the
  normal way (sync at load included: read the switch's state, send a vJoy pulse if it differs; that also
  solves the desync parked as [M2](EDGE_CASES.md#modes)). vJoy falls short twice: **setting a value** (a frequency, a
  heading: a button only steps) and **switches with no binding** in MSFS's controls (add-on aircraft). So **a "send
  to the sim" action**, open to every user in the stack; the guide,
  the recipes and the presets show the vJoy way first (control the narrative, DESIGN.md "Each editor's help").
- **Aircraft profiles**: SimConnect names the loaded aircraft; the game link with one more level (the game, then
  the aircraft). Worth doing early: a tester flies many planes, from a Cessna to four-engine jets.
- **No boutique aircraft for now**: standard sim variables and events only, which cover the stock planes
  (the Baron is one). Study-level add-ons (PMDG, Fenix…) keep their switches in their own
  variables, often reached through a helper module inside the sim (MobiFlight's): a "most wanted" list later, as
  feature requests.
- **Panels: we coexist first, we drive their displays later.** A tester's Winwing 3N Glareshield (a PAP-3N 737
  autopilot panel with LCD readouts, two PDC-3N EFIS panels) is driven by Winwing's **SimAppPro**, and stays so.
  A panel's buttons and encoders are plain inputs
  (vJoy, or a command); its displays are a backend per brand, like LEDs: later, one brand at a time. So
  the one-stop shop is, for a first version, **one stop for flight controls** beside the panel makers' apps.
  **Driving them stays a goal** (SimAppPro links a tester's panel well only for the 737): for the standard aircraft, the autopilot
  and radio values SimConnect gives (heading, altitude, speed, vertical speed, course, AP modes, NAV and COM, baro;
  from memory, to check on the SDK) are what the PAP-3N shows. The EFIS controls (map mode, range) are
  often per aircraft. Boutique aircraft stay out, as above. **Order unchanged**: the companion first (the displays
  need its data), then a planning pass on Winwing's display protocol (undocumented; check the community's projects
  first; a panel sent by Winwing would help).
  Coexisting is HidHide's whitelist: the guide's [HidHide page](guide/hidhide.md#other-apps), "Keep your other
  programs working"; Winwing as a brand entry (DESIGN.md "A brand is more than its LED scheme").

**What the sim gives** (from memory of the SDK, to check before building): sim variables (hundreds:
gear, flaps, lights, autopilot, radios, fuel, speeds, on the ground), sent on change; events to send (the sim's own
commands); system events (aircraft loaded, flight started, paused, crashed); the aircraft's title. The gear in
states and values, not timers: the handle (up / down), each gear's position (0 up, 1 down, between: moving), its
damage; "moving" and "failed" are the companion's to derive, the blinks and colors ours to give.

**A setup seen**: SPAD.neXt does the bindings, per plane (no easy way to do it in
JG), likely not the LEDs; SimAppPro drives the Winwing panels; a Turtle Beach VelocityOne Flight (a stick and
throttle with a 12-RGB-LED status panel showing MSFS warnings through Turtle Beach's own app: likely the LEDs our
question missed). Several apps open at once are cumbersome; SPAD's logic is one-to-one, no action stacks,
modes, curves or zones: those are our core and must stay so, the companion apps are a bonus.
**SPAD.neXt** (2026-12-08, from forums): closed, paid (a perpetual license plus update
subscriptions), devices straight to the sim's events with per-aircraft profiles (MSFS's own bindings left empty);
some community sentiment that it's fading, few MSFS 2024 profiles.

**The SDK's terms against our license** (read from the SDK licenses of
[MSFS 2020](https://docs.flightsimulator.com/html/Introduction/SDK_EULA.htm) and
[MSFS 2024](https://docs.flightsimulator.com/msfs2024/retail/introduction/sdk-eula/), the same terms; not a lawyer's
reading):
- **What we make is allowed**: the SDK is licensed "to develop MSFS Add-Ons", add-ons and plugins included; we keep
  the rights to our own code; nothing in it forbids an open-source add-on. Two duties: never say or imply that
  Microsoft endorses us; and its "Competition" clause (no competing simulator, no use of the SDK "for … AI or machine
  learning") doesn't touch us: we use the SDK to talk to the sim, we don't feed it to an AI.
- **Shipping SimConnect.dll in our zip: not yet.** The terms forbid distributing the SDK "except for any
  distributable code", and no document says SimConnect.dll is distributable code. Developers have asked since mid-2026;
  Asobo's only answer (2026-10-28): forwarded to Microsoft, no answer yet
  ([the thread](https://devsupport.flightsimulator.com/t/is-the-unmodified-simconnect-dll-distributable-code-for-a-commercial-external-add-on/18701)).
  The SDK's own Visual Studio setup does copy the DLL next to the app's exe (a hint it's meant to travel with apps, not
  a permission), and many apps ship it anyway. **Decided**: we don't ship it until Microsoft answers; we watch that
  thread (no need to ask again, a dozen have). Meanwhile the companion **loads the DLL it finds on the user's PC at
  run time**: from the MSFS install if the sim puts one there (**to confirm on a real install**: Steam,
  MSFS 2020 and 2024), else from the SDK (free, from the sim's developer mode: friction for the
  user, said plainly in the guide).
- **A rule for the Rust binding we pick**: nothing of Microsoft's inside our exe or our crates. A crate that bundles
  SimConnect.lib or the DLL, or links statically, is out even when the crate itself says MIT (`cargo deny` only sees
  the crate's own license). Loading the DLL at run time (by name, like vJoyInterface.dll) is the safe shape.
- **The GPL side**: the GPL frowns on a GPL program loading a closed library that isn't part of the system
  (SimConnect.dll isn't Windows'). The clean fix is ours to give, as every line is ours (nothing
  from Joystick Gremlin): **an extra permission (GPL-3.0 section 7) to use SimConnect**, as other
  open-source MSFS tools do. Decided: on the companion only (the main app never touches SimConnect), written into its
  license from its first commit; it holds as long as every line of the companion and the crates it uses is ours or
  under a permissive license (MIT, Apache), which taking no outside contributions already keeps.

### The MSFS add-on, its first step (the planning pass)

The first real add-on on step 1's plug (the add-ons folder, the wire, the game device). **Still exploring**.
**The order**: the one-numbering follow-up in the core (built), then **the number kind** (a core PR, built), then the add-on.
1. **Read only**: nothing sent to the sim; "send to the sim" waits for the game
   commands step, vJoy covers the buttons meanwhile.
2. **A starter list**: the gear (the handle; each wheel up, moving, down; **a "retractable gear" state**, as a fixed
   gear always reads down), flaps, parking brake, the lights, on the ground, stall and overspeed warnings, autopilot
   master and its modes; airspeed, altitude and vertical speed as **numbers** (point 6). **The altitude is the
   indicated one**, the altimeter's, so it depends on its pressure
   setting (−282 ft on the runway with the altimeter not set); a height above the ground, later, if a stack
   wants one. **The engine type and the engine count** as states (for the game state layer: a
   config per kind of aircraft), in a pilot's words: the type piston, turboprop, jet,
   helicopter (the SDK's turbine helicopter: a piston helicopter reads `piston`), none (gliders) or other (the SDK's
   "unsupported"); the count 0 to 4, then `more`. **Checked with `--probe`** (MSFS 2020): King
   Air 350i turboprop 2, TBM 930 turboprop 1, C172 piston 1, CJ4 jet 2, Cabri G2 piston 1; **the Volocity
   (electric, 18 rotors) reads piston 1**, so an electric aircraft can't be told from a piston single by these two. Added last in the sim's data order, so an older recording still replays.
   **The aircraft's category first, the engine type and count as refinements**:
   a `category` state, `airplane`, `helicopter` or `other`, from the
   sim's `CATEGORY` text (its own request, the add-on turning it into a state: nothing new on the wire). The probe: the
   C152 and the Volocity `Airplane`, the Cabri G2 `Helicopter`. The fuel capacity was probed for electric aircraft
   and left out: the Volocity carries a token 1 gal, not 0.
3. **The sim's own life**:
   the add-on writes every system event and state it gets to **a log of its own**
   (its last two runs, `msfs.log` and `msfs-before.log` in SideStick's logs folder: how a problem on a sim we can't check is understood), no wire line; it
   sends only what proves useful. **On the wire and the card**:
   SideStick On with the sim not up, or the sim booting: **silent** (no `hello`; the
   card's "Waits for MSFS"), the add-on looking for the sim's process every few seconds before any connect;
   connected: `hello`, the list, then **`quiet menu`** in the menus (a new quiet reason), `quiet loading` while a
   flight loads, `live` in flight, **`quiet paused`** (the pause is a quiet reason, not a state); the
   sim's quit or its process gone: `closed`, then silent again.
4. **SimConnect.dll** (checked on a real PC: MSFS 2020 on Steam puts it beside `FlightSimulator.exe`, unsigned, no
   version info): the add-on finds **the running sim's exe** and loads the DLL beside it by full path, the right
   version always. **One add-on for 2020 and 2024** (2024's
   folder still to check). **Not found** (the user flies the sim, so the DLL is somewhere on
   their PC; the SDK isn't the answer): a red line on the card, **"Can't find SimConnect"**, with **"Find it…"**
   (a file picker: the user points at their `SimConnect.dll`, remembered for that add-on and passed to it at start)
   and the guide's page saying where it usually sits; the SDK only as the guide's last resort. A required add-on in
   that state is a red flag in game, as any red (the voice box will say it).
   **How:** (a) the add-on's `addon.toml` names the file in `[needs]` (`file = "SimConnect.dll"`, the
   picker's filter; `name = "SimConnect"`, the card's word), so "Find it…" is any add-on's; (b) the picked path is kept
   in `bindings.toml` (the add-on's `[[addon]]`, `needs = …`: this PC's, never in a report) and passed as `--needs`,
   absolute only; (c) an add-on with `[needs]` that can't load it **exits with code 3**: no crash counted, no restart,
   the red line on its card and one red toast in game. **Then**: it tries again after a pick or at the next
   Switch on, never on a timer (SideStick can't see the sim start once the add-on has
   ended); **the sim's own DLL first, the pick after** (one add-on for 2020 and 2024: a DLL picked
   for one never loaded into the other while the other has its own); the sim found with its folder unreadable, the
   pick alone, nothing to load is code 3 (a DLL already loaded is kept).
   **Can't load**: a `SimConnect.dll` that's there but refused
   (a wrong version, a missing runtime, a missing function) is **exit code 4**, under the same rule as 3 (only from an
   add-on with `[needs]`, otherwise a crash): "Can't load SimConnect → Find it…", the detail saying it may be the wrong
   version. Decided by the file on disk, not by Windows' error (its "not found" also comes from a DLL whose own
   dependency is missing): any candidate there and none loaded is 4, so "can't load" wins when both apply. **A pick
   that didn't work says so again** (the toast once more): the user just acted.
   **At profile load, not only at Switch on**:
   (1) **the last real try remembered on this PC**: `last = "found" | "cant-find" |
   "cant-load"` in the add-on's `[[addon]]` of `bindings.toml` (never in a report), written by the GUI's home when it
   changes (the file's one writer; `run` alone keeps nothing); at the next profile load the card already says
   "Couldn't find SimConnect last time → Find it…" (or "Couldn't load…"); a new pick clears it. (2) **A kept pick
   that's gone**: looked at when `bindings.toml` is read, after a pick and every 30 s, on a short-lived worker (never at
   each card refresh, never on the controller: a path on a dead network drive can block for the SMB timeout): "The
   SimConnect you pointed at is gone → Find it…", before the last try's failure. **Connected while it's gone, the pick
   is forgotten**, its orange with it; two sims, one needing the pick, get "Find it…"
   again, the accepted cost. So is a pick that worked and went later in the session (a drive unplugged mid-flight): it
   is forgotten too, "Find it…" once more when the drive is back. (3) **Orange before the real try, red after**:
   Off, and On while the add-on waits for its game; the doctor's Add-ons line says it at Switch on (any
   orange asks first). **An optional add-on, the optional device's way**: its warning is a gray
   note on the card and in the doctor, nothing asked at Switch on; its real try failing is told once, **orange at
   most** (red for a required one).
   `[[addon]]` in `bindings.toml` takes fields it doesn't know: an older build reads a
   newer file, drops them if it saves; the rest of the file stays strict. (4) **A "just
   look" mode later**, once we know where MSFS 2024 and the Store put the DLL: a Store install's folder
   is unreadable, so it would say "can't tell" exactly where a missing DLL is likeliest; then per install type,
   reusing `sidestick-game-detect`'s launcher readers.
5. **The aircraft's name with the game state layer**, not now: it needs a text kind on the wire. **Its real
   designation, liveries out**: a C172 is one name whatever its
   paint (the sim's `TITLE` carries the livery; its ATC model or type may not: to probe then).
6. **The number kind**: a value
   with a unit and no bounds (airspeed, altitude, vertical speed), the unit on the wire and in `addon.toml`, zones
   typed in that unit. **Aviation units** (knots, feet, feet a minute), metric only if asked. **The let-go margin**:
   **a default per number from the add-on, editable** in the zone (airspeed 5 kt, altitude
   50 ft, vertical speed 100 ft/min: "above 250 kt" on at 250, off below 245), not the axes' 2 %.
   **The units caveat** (the sim may send what the user picked in its options; from memory, a client
   names the unit it wants): **the probe** with the add-on's first commit (`--probe`): airspeed and altitude asked
   twice each, in knots and km/h, in feet and meters, printed once a second on the ground, then the sim's units
   switched (Imperial, Metric, Hybrid) live and after a new connect. Holds if the knots and feet never move.
   **How it's built** (in the core): on the wire `number airspeed knots`
   (then `set airspeed 251.5`, any finite value, never clamped); in `addon.toml` `[[number]]` with `key`, `name`,
   `unit` and `margin`; in a profile `from = { game = "msfs", number = "airspeed" }` and its zones
   `zone = { id = "z4", name = "Fast", at_least = 250, unit = "knots", margin = 5 }` (`at_most` the other end, either
   or both; `margin` left out: the add-on's default, 0 when its list isn't known). Units are key words (`knots`,
   `feet`, `feet-per-minute`). A zone typed in a unit the add-on no longer says is never on, and the name reads as
   missing (C13's broken look). A condition reads a number through its zones only.
   **The zone editor** (sketch `docs/gui/number-zone-editor.html`, validated):
   `addon.toml` goes to **format 2** for a number's `shown` ("kt"), `shown_many` ("notches") and `whole = true`
   (flaps: the panel takes no decimals); build 10 refuses a format 2 list, as it
   should. A zone with **neither end** is saved and never on ("no range yet", the panel's fresh zone). A new zone is
   typed in the add-on's unit: **none on this PC, no "+ Add → Zone"** on a number (EDGE_CASES Z15). "Use km/h" (Z13) takes the add-on's unit for the zone **in every mode** (one unit per zone), the panel says so. A zone on a game input **starts empty** (otherwise there's an LED to delete for a zone only a condition reads), **unless the user picks what it holds** ("Zone › LED", "Zone › Mode switch"). **A typed number takes a point in every language** ("120.5", French too): no thousands in a field, a comma refused (orange), never read as thousands (English read "120,5" as 1205). The margins and the wrong
   unit are worked out at a load, a switch or an edit, never per step.
   **Every list of an add-on's inputs is sorted by name**, A to Z in the language's order:
   the device view, the game states editor, every picker;
   the list file's order stays underneath (the wire's). **The card counts states as the user sees them**:
   MSFS's "23 states", not their 58 values.
   **An add-on added while On** (Settings › Add-ons › Refresh): **its card says it starts at the next Switch on**,
   not the Off look alone.
7. **The recorder, from the start**: a recorded flight (taxi, a gear cycle, pause, an aircraft change)
   replays as a fake sim in the add-on's tests (off Windows too).

**The internals**:
- **The binding**: about ten functions by `GetProcAddress`, our own structs, nothing of Microsoft's in our crates
  (the binding's rule above); its message structs as the SDK's header packs them (`#[repr(C, packed)]`, read by copy).
  **`GetNextDispatch`, never `CallDispatch`**: no callback, so no panic unwinds through Microsoft's code. One thread
  owns the handle and waits on SimConnect's event with a 250 ms timeout (the add-on's own beat); stdin's close on a
  second thread, as `fake_addon.rs`.
- **The rate**: states on change, at once; numbers capped at about 17 a second with a small change ignored (0.5 kt,
  10 ft, 50 ft/min, to tune), so a value moving every frame doesn't wake the run loop at 144 Hz; **a number's settled
  value is sent after about a second with nothing sent** (a throttle eased below its small change still reaches it).
- **The recorder at our own interface**, above the binding: what the add-on receives (data by name, system events,
  with times), replayed into the pure translation whose output is wire lines; the binding `#[cfg(windows)]`, the
  rest tested off Windows. **Real recordings never enter the repo**: they're replayed by hand on the test PC and more are recorded when a test needs one; the repo keeps the small handmade fixture for CI. Recordings hold aircraft titles only, no paths.
- **Where it lives**: a repo of its own, [sidestick-msfs](https://github.com/sidestick-gremlin/sidestick-msfs), with its own versions and zip and the GPL section 7
  permission for SimConnect. The permission covers what's linked into its exe, so **it writes
  its wire lines itself and takes `sidestick-core` as a dev-dependency only** (its tests check its output with the
  link's parser, from the oldest SideStick it runs with). `KNOWN` gets `msfs`.
- *The three performance questions*: (1) the number kind's zones on every update (the benchmark profiles get a
  number input with that PR); (2) nothing new in SideStick's threads (the add-on is its own process), at most about
  17 value wakes a second plus state changes, measured by `run --stats`' `game` line; (3) no budget change.

## Game readers: the shape

Both readers above (Star Citizen's telemetry, MSFS through SimConnect) brought together. The fake companion
is built first.

**Decided:**
1. **The companion is a virtual device on home**: a card for the game while its companion runs, its values and states as inputs, each with stacks on the
   actions page like any input. **Never mapped to vJoy**, and its stack sends nothing to the game (the six points, point 1). Stripped of what a real device has and it doesn't need:
   the health file, the vJoy fit, press to find, HidHide, calibration, the pre-map. **Its identity**: a signature the
   companion carries (our arbitrary one), standing in for a device's fingerprint. **Lost = a missing device**:
   back to rest (what it held is let go), nothing fires; back again, the next real value counts as usual. **The
   doctor** has a line per companion detected, with its own failures (the game's server silent, the companion
   failing). The engine half exists: "Virtual inputs are first-class nodes" (DESIGN.md), a game input one more
   virtual input whose source is the companion. **No modes on it**:
   one stack per game input, in every mode; a "mode is active" condition
   in that stack is the way out if a case comes up. A container in a button's stack follows that button's modes, as
   any stack does.
2. **Its inputs' kinds**: a value with known bounds (hull %) as an axis, zones on it as usual; a value with none (an
   airspeed) as an arbitrary number with a let-go margin ("above 250 kt, back under 245"), the companion giving the
   kind and unit (to check with what each game's telemetry gives); a state (gear down, seated as pilot) as a button
   or a short list.
3. **The telemetry container, in the user's own stacks**, stays as the first way to manage actions:
   "+ Add" in a stack, "{companion} input", then the actions under it. It names what it reads ("from Star Citizen:
   Shields"), its dot live, edited like a zone. **The actions under it run on either trigger**: the input it lives
   on, or the game; without the companion, the input still does it (the rig keeps working). The actions above it
   answer only to the input, as today. **Held with two triggers**: held while either holds, let go only when both
   have. **Its link to the game device, and the reading order**: the game device is the
   telemetry in full, like a device's raw input, read first; a container reads **that same raw input**, never the
   result of the game input's own stack; its own range and the actions under it stay inside the container. So the game
   input's stack and the containers reading it run side by side, each on its own trigger, with no order between them
   (no loop possible there). The link is the name of what's read: a companion gone or an input renamed by a patch
   shows the container reading something missing, as a condition on a deleted zone does.
4. **Waits** in any macro-like editor (actions, LEDs, macros): "wait until the gear is moving", then "until down".
   **Each wait has a fallback time**, editable like a press's duration, **3 s by default**: the companion alive, the
   game's answer wins (no limit); lost, the timer runs, then the stack carries on (the game goes on, so does the
   stack). **Lost** = no news for about a second, a crash or a silent server alike; lost during a wait, the timer
   counts from the loss. **A new press cancels a pending wait** (gear down then up again: the old "down" wait goes).
   **Planned**: "The waits on the game: the planning pass" below.
5. **Conditions** read the game's inputs as they read a device's ("while the gear is down").
6. **The LEDs' truth**: a toggle's LED shows the game's real state when the app switches On (fixes
   [G5](EDGE_CASES.md#led-control)). **Never the other way**: the app never moves the game to match a lever.
7. **Game warnings on the LEDs** (a layer between the setup and the app signals): **a priority level in the
   LED action editor** (none, warning, critical: a checkbox couldn't
   rank) puts that action in the layer, e.g. on the game device's hull zones ("under 50 %: blink orange, warning;
   under 25 %: red, critical"), a blink from the current LEDs; **the most severe wins**; two of the same level: the
   last started wins, the other back when it ends.
8. **Game commands**: an action in the stack pushing to the game (a SimConnect event, COM1's value, Star Citizen's
   absolute pairs `v_deploy_landing_system` / `v_retract_landing_system`), run as a vJoy output is. **Allowed, warned
   about, not blocked**: a lost companion is reported
   like a missing vJoy device; the guide shows the vJoy way first. **Inputs and outputs stay apart**; a loop
   (a game state firing a command that changes it) gets the same checks as vJoy's.
   **Planned**: "Output to the game: the planning pass" below.
8b. **Every concept stays game-agnostic**:
the MSFS add-on is the first, not a special case. What SideStick sees (the wire, the
   kinds, the states and numbers, game commands, the doctor's line, "Find it…" for a file the add-on needs, the
   recorder and the probe) is named and shaped for any game; what is MSFS's own (SimConnect, its variables, its units,
   its catalogue) stays inside the MSFS add-on. A design or a review naming a game where a concept would do says so.
8c. **An add-on can carry its game maker's limits**:
what the game's maker allows is the add-on's
   to declare in its `addon.toml`, SideStick enforces it, game-agnostic. Star Citizen's (IDEAS.md "Star Citizen's
   telemetry", CIG's rules): its inputs drive no output (LEDs, modes and conditions only), a macro waits on its state
   for LEDs only, its commands only from the player's press. MSFS has none: it reads and pushes commands (SimConnect
   output: "Output to the game: the planning pass" below). A new add-on's design starts with its maker's terms.
9. **No profile swap from the game** (the aircraft, the ship): **the game state layer** (below) does it: the profile stays the game's (game detection as is), the aircraft or ship picks a mode.
10. **The companion's life**: the app starts it when the linked game is detected and stops it with the game. On
    connect it sends **its list**: inputs and commands, each with a kind, a unit and a range, the names in the user's
    words from its own translation file, the protocol's version (an unknown version refused).
11. **The order**: first **a fake companion** playing a script (the gear cycling, a value rising and falling), so the
    engine side is built and tested with no game; then MSFS; then Star Citizen once CIG's server runs again (it
    may bring use cases we haven't thought about); **then DCS World** (the base game and its free aircraft, so we can test it without buying). From memory, to check then: DCS
    shares its state through a Lua export script in the user's `Saved Games\DCS\Scripts` (`Export.lua`), which the
    add-on would add to (alongside DCS-BIOS, SimShaker and the like, never replacing them), and a multiplayer server
    can restrict exports.

**Performance**: telemetry arrives at about 17 a second and is handled between updates (a few zone checks); one
thread more, the pipe's reader (its number in `run --stats`); nothing on the stick's path, no budget change.

**Open, later:**
- Aircraft profiles that are 90 % the same (a Cessna, a Baron): **answered by the game state layer** (below).
- **The gear as one value** (0 up, 1 down): dropped (MSFS's "failed" doesn't fit).

**Read against the engine as built**: **buildable, most of it reuse**. Six points wanted a decision before the fake
companion (below, "The questions"); the rest is the engine's side.

*Fits as it is:*
- **A game device is a device to the engine**: a `DeviceId` made from the companion's signature, its inputs in the
  same input state as a stick's. Conditions, zones and stacks read them with no change. Its return after a loss
  reuses [D16](EDGE_CASES.md#device-identity): the next real value counts as usual, nothing fires for what didn't
  change.
- **The pipe's reader**: its own thread; the engine takes the latest values at its next wake, as it does the focus
  watcher's news. No new wait on the hot path; at 17 updates a second, a wake already comes sooner than the next value.
- **No modes on a game input**: its stack lives in the default mode and every mode inherits it (as today); the GUI
  just never offers to edit it in another mode.
- **The LEDs' priority level**: one more term on top of today's ranking (held over released, own over group); the
  app signals stay above it (they're the LED thread's). The blink over the current LEDs is what's under, as built
  ([DESIGN.md "LED control"](DESIGN.md#led-control), the LED canvas, point 16). One change from
  [C10](EDGE_CASES.md#conditions): two of the same level, **the last started** wins, not the last in the profile (the
  start time is there already).

*The engine's changes:*
- **A third family of devices**: today a device is a stick (physical) or the profile's own zones and merges
  (virtual). A game device is neither: never in the profile's physical devices (no missing-device notice at Switch on
  with the game closed, the normal case; no bindings line, pre-map, HidHide or health file), never skipped like a zone
  either (it comes and goes). A small change, in the few places that ask "virtual?".
- **Lost skips the grace**: a stick briefly away keeps its state for 9 s ([D15](EDGE_CASES.md#device-identity)):
  its conditions keep their last value and its LEDs keep showing. For a game device that would keep "hull critical"
  blinking and "while the gear is down" true for 9 s after the game is gone. So a game device lost (the reader's
  "no news for about a second") counts as gone at once: its conditions read off (then their `not`), its LEDs drop,
  what it held is let go. The timing: "The six points, decided", point 6.
- **The kinds**: a value with bounds (hull %) is an axis, the companion scaling it from its range. **A state with a
  short list** (gear: retracted, deploying, deployed, retracting) **is a button per value**, one pressed at a time: no
  new kind; a condition or a container reads "gear deployed" like any button. **A value with no bounds**
  (airspeed) is the one new kind: a number in its unit, with its zones in that unit and a let-go margin of their own
  (today's is a fixed 2 % of an axis). The profile names what it reads; the name is matched to the companion's list
  on connect.
- **Waits are the biggest change**: a macro today is a fixed timeline (where it is depends only on the time since its
  start); an LED list is worked out once, at load. A wait on the game makes both open-ended: a run keeps where it
  is (its step, since when) and moves on when the game answers or the fallback runs out. Contained in the macros and
  the LED lists, with tests on both.
- **Game commands are events, not states** (a stick's button is held, "deploy the gear" is sent once): a list per
  update for the reader to send, as the mouse wheel's steps are today; a value (COM1) sent when it changes.

*The questions, each with a first proposal ("The six points, decided" below replaces them where they differ):*
1. **What the game may trigger in a container.** The actions under it run on either trigger; one that sends to the
   game (a vJoy button, a key, a game command) would then move the game, against point 6 ("never the other way"). A
   toggle bound through vJoy even loops: the game says "gear down", the container pulses gear, the gear goes up.
   **Proposal**: on the game's trigger, only what shows runs (LEDs); what goes to the game fires from the user's
   input only.
2. **"Held while either holds" hides a desync**: lever down, gear raised by a key, the LED stays green. **Proposal**:
   the companion alive, the game decides; lost, the input does (the waits' rule: the game's answer wins, else the
   fallback). The price: the LED changes when the game answers, a frame or two after the lever, which a wait at the
   top of its list covers ("moving" until down). It also keeps the stacks free of two sources into one
   ([DESIGN.md "Composable inputs and actions"](DESIGN.md#composable-inputs-and-actions): no fan-in until merges need
   it), though "either" would be cheap too, built like
   a zone.
3. **"A new press cancels a pending wait"**: today a macro always runs to its end and never starts again while it
   runs ([Q1, Q9](EDGE_CASES.md#macros)). **Proposal**: a run that starts waiting on a game input stops the run
   waiting on the same one (gear up's "until up" ends gear down's "until down"), letting go of what it held, as a
   profile switch does (Q9). Keyed
   on the game input, not the button: gear up and down are often two buttons of one switch.
4. **Loops through the game**: our loop check follows our own paths (a macro pressing a device's button); a command
   changing the game input whose stack sent it goes through the game, out of its sight. **Proposal**: the companion's
   list says which inputs each command moves; the check warns as for vJoy (allowed, warned about); a runtime net
   on top (a command sent from a game input's stack at most a few times a second).
5. **The name "companion" is taken**: the companion process ([GLOSSARY.md](GLOSSARY.md)) is our own second exe,
   the notifier. **Proposal**: rename that one "the notifier" in the docs and the code (its command is
   `sidestick notifier` already), so "companion" is the game's alone.
6. **Three clocks for "lost"**: the plan has lost after about a second, a wait's fallback of 3 s counted from the
   loss; the engine's grace of 9 s for a device. **Proposal**: lost at 1 s, then gone at once (above: no grace
   for a game device), the waits' 3 s from there. What you'd feel: a game that hitches for over a second drops its
   LEDs and conditions until its next update (a fraction of a second later), where a stick's VPC save doesn't. If
   that flicker shows in tests, the second goes up, not the grace.

*The three performance questions*: (1) game inputs, their stacks and containers run on every update like any input:
the benchmark profiles get a fake companion's inputs. (2) One thread more, the pipe's reader, off the hot path: its
numbers (updates a second, its lag) in `run --stats` and the session log. (3) No budget change.

**The six points, decided** (they replace the proposals above
where they differ):
1. **What the game may trigger in a container: the design stays as planned**: containers may send to the game; **the
   game device's own stack never does**. Its stack holds only what shows (LEDs, their warning levels): no vJoy button or axis, no key or
   mouse, no game command, no mode switch (the game state layer does that); the profile check and the stack editor
   refuse them. Automation stays possible as a container under one of the user's own controls, where it's seen and
   the rig works without the telemetry. An arbitrary rule, not an engine limit.
   Moving where things go to the game only moves the loop.
   A loop needs a game trigger firing
   something that reaches the game; an absolute command echoed back (deploy when already down) changes nothing.
   **Two safety nets**: (a) **the same-input rule**, at edit time, **one way only**:
   **read then send is refused**: the actions under a container reading a game input can't move that same input (a
   container on "flaps 80 to 100 %" can't send a flaps command); **send then read is the normal case**: a button's
   own actions send "gear down" and a container in that same stack reads the gear for its LED. The add-on's list says
   what each command moves; vJoy and keys are invisible to it (the breaker's part). (b) **a breaker** at runtime
   (point 4).
2. **"Held while either holds" becomes: your movement fires, the game decides what's held.** The lever's movement
   still fires at once (lever down sends "deploy" without waiting); the game alive decides the held state the
   container's lasting things follow (its LED); lost, the input does. Gear raised by a key with the lever down: the
   LED goes off, the truth. The same rule we already accepted for a simpit's analog nature.
3. **A newer press cancels the pending waits of older presses** on the same game input (keyed on the game input,
   not the button), letting go of what they held as Q9; runs started by the same press live side by side. The
   game fires the other waiter anyway, so it's transparent for the user.
4. **Loops through the game**: the same-input rule (point 1) first; then **the breaker counts fires, not flips**: a
   path triggered by the game that sends to the game more than N times in T seconds (start at 5 in 2 s, tuned in
   tests) is **cut and warned about** until the next switch On.
   It catches loops across two inputs and through vJoy or keys. **It counts the fires of
   the game's changes only: a macro's own repeats don't count**, so a
   repeating macro held by a game state isn't cut.
5. **The name: "game telemetry"** (the community's word). In the UI always with the game's name in front
   ("Star Citizen telemetry", "from Star Citizen telemetry: Shields"), never "telemetry" alone (it would read as the
   app phoning home). In the code and the notes: **game telemetry** for the feature, **the telemetry add-on** for
   the exe; "companion" and "game reader" go. Our popup exe becomes **the notifier** (its command already is);
   users never see that name.
6. **"Gone" and "quiet" apart**, through a richer pipe (the add-on has its own thread already, so no extra cost):
   the add-on sends **a heartbeat** of its own, and **why the game is quiet** (loading, paused, no data from the
   server, game closed). **The game telemetry is a device, with a device's waiting rules** (M15, for consistency): **no heartbeat for 1 s** (the add-on
   crashed) is **a dropout** as a stick's ([D15](EDGE_CASES.md#device-identity)): the 9 s grace, values frozen,
   outputs neutral; past it, gone: what it held is let go, conditions reading it read off. **"Game closed"** (the
   add-on's or game detection's): gone at once. **The game state config is the exception**: it stays applied while
   the game runs ([M15](EDGE_CASES.md#modes)). **Quiet**: the last values hold as long as it lasts (LEDs, conditions). **Waits**:
   **lost or gone, the row's time runs** and their list
   carries on; **quiet freezes the wait** until the game talks again (a sim paused ten
   minutes shouldn't carry a macro on into a paused game); the game's real state corrects them when it's back. The doctor
   shows the reason ("Star Citizen telemetry: loading"); the fake add-on scripts "loading" to test it.

**The six points and the game state layer, read against the engine as built** (the step skip
included). The design holds; what follows is how it meets the engine. **None blocks the first build step**
(the game device and the fake add-on) except (1) and (2), both the engine's.

*The engine's internals:*
1. **The wake.** The run loop waits on the devices' DirectInput events only (`wait_any`): a telemetry value would be
   seen up to 20 ms late, at the next timed wake. The reader thread gets an event of its own in that wait (one handle
   more; the devices keep 62). Blocks step 1.
2. **The step skip.** Telemetry values are inputs, so a change steps the engine by itself. Three things for the build:
   - every clock of the six points goes through `next_change`: a wait's 3 s, and gone's 1 s if the engine counts
     it (better: the reader says "gone", an input like any other);
   - a command sent to the game is a one-shot, like a wheel step: the step after it isn't skipped;
   - a value that changes every frame (speed, altitude) steps every update. The reader feeds only the game inputs
     the profile reads, as `run` opens only the devices it needs. Blocks step 1.
3. **The config picked inside the step**, from the game inputs, as a mode switch is (the stacks in charge worked
   out again, `effective`), not set from outside the step: the step skip, its test and the mode tests cover it
   as they are. Blocks the layer's step only.
4. **The same-input rule needs the add-on's list at edit time**, mostly with the game closed. Proposal: the list
   is a file shipped beside the add-on, read by the editor; the connect still checks it against what the add-on
   sends. Blocks the containers' step.
5. **The held state changing hands at gone** (point 2: the game's, then the input's): the switch makes no press
   and no release, so no command fires from it. A test in the containers' step.

**(1) to (5) are agreed** as proposed. (2): the reader says "gone" (an input),
the engine doesn't count the heartbeat. (4): with no list file beside the add-on (a profile shared to someone
without it), the editor says "not checked", never silent. On the rebind: **D32 and D33 agreed** (the walk written
field by field, the links kept in the parked entry).

*What's seen or felt:*
6. **The breaker against a legitimate repeat**: a repeating macro held by a game state (repeat_ms 300, "while the
   gear is down") sends more than 5 in 2 s, so it's cut. Proposal: a macro's own repeats don't count; the breaker
   counts the fires of the game's changes only. Blocks the containers' step. **Agreed**: in
   point 4 above.
7. **Gone with a config active**: a game state config is bindings, not cosmetics. Today, the add-on crashing
   mid-flight (no heartbeat for 1 s) drops the config, so the stick changes under the hand, then again when it's
   back. [M15](EDGE_CASES.md#modes). Blocks the layer's step. **Decided**: the
   telemetry follows a device's waiting rules, the config stays while the game runs (M15, point 6 above).
8. **A config change is a mode change nobody pressed**: [M16](EDGE_CASES.md#modes). Blocks the layer's step.
   **Agreed**: the mode switch's rules, in M16.

*Performance (the three questions):*
1. On every update: the game inputs, through the compare and the stacks reading them; the benchmark profiles get a
   fake add-on's inputs (as planned), the config change stays off the hot path (a mode switch's work).
2. One thread more, the pipe's reader, and one event in the run loop's wait: their numbers in `run --stats`.
3. No budget change.

*A build order* (each a step of its own, the test after each): the game device and the fake companion (kinds,
reader, home's card, the doctor's line, conditions), then
**the game commands** ("Output to the game: the planning
pass" below), **then the waits, then the containers and the LEDs' priority level** (commands
and waits are one story, "press, the game acts, wait for it"; the containers and the warnings another, the game's
state driving things).

**Step 1, PR 1 as built: the game device in the core**:
- **One device per add-on**: `DeviceId::game(signature)`, the same on every machine, told from the ID alone (a
  version 8 UUID with our mark: never a random device's version 4, the zones' nil or the merges' top range). Never a
  profile device: no missing-device finding, bindings, pre-map, HidHide or health file. An ID like it written by hand
  as a `device` is refused.
- **No 8-axis limit**:
  a value with bounds is `Control::Value(n)`, read as an axis (zones,
  conditions through a zone) and never sent to vJoy; a state's value is a button (one pressed at a time).
  **A game input sends nothing** (the six points, point 1): its stack and its zones' hold an
  LED, a zone or a mode switch only (the mode switch is the user's own
  setup, nothing sent), never a vJoy button, a key, the mouse or a macro (the profile check and the stack editor refuse
  them; a game never drives vJoy). A game state may still press one through a container in one of the
  user's own stacks (a later step). The number kind (airspeed) is its own PR, after.
- **The file, by name**: `from = { game = "star-citizen", value = "hull" }`,
  `from = { game = "star-citizen", state = "gear", is = "deployed" }`, the same in a condition. The profile numbers
  the names in the order it meets them; only the names reach the file. The numbers are an identity within one
  loaded profile only: **Live edit matches game stacks by name** (the name is the identity in the
  file), built with PR 3's editor, which adds names through `game_inputs` (appending).
- **Losses**: the heartbeat lost (the reader stops feeding) is a stick's dropout, D15 as is; `game_closed` is gone at
  the next step (no grace) and bumps the step skip's `touched`; both give the game's own news
  (`take_game_gone`: silent or closed), never `DeviceGone`. A session log line for now; the notification and its
  words come with PR 3.
  **The reader's contract**: it stops feeding a closed game's inputs in the same wake; fed again, the game is back
  afresh.
- **Hold inputs** leaves a game's values live, as its states: [E6](EDGE_CASES.md#engine-states-off--on), agreed.

**Step 1, PR 2 as built: the link, the reader and the fake add-on**:
- **The wire, version 1**: ASCII lines on the add-on's stdout. `hello 1 <signature>` first (again after the game
  restarts: it clears everything said before); the list, `value <key> <min> <max>` and
  `state <key> <value> <value>…`; then `set <key> <number or value>`, `beat` (at least every 250 ms),
  `quiet loading|paused|no-data` and `live`, `closed`. Keys are `a-z 0-9 _ - .`, at most 64: stable words a profile
  stores, the same in every language (the words shown come from the add-on's own translation file, later). Lines are
  capped at 1024 bytes, the list at 512 inputs and a state at 64 values; NaN and infinities refused, a value outside
  its range clamped. A refused line is counted (the first 5 logged) and the link goes on. After `closed`, nothing
  until a new `hello`; a `hello` without a `closed` clears every value (gone after the grace if none is set again).
  The whole grammar in `crates/core/src/game/link.rs`.
- **The link** (`GameLink`, core, tested off Windows): pure, the time passed in. No `beat` for 1 s: silent, nothing
  fed (a dropout, D15's grace from there); the add-on's output closing is the same (never "closed": only the add-on
  knows the game closed). Quiet holds the last values. Only the inputs the running profile reads are fed, by its own
  names, so a profile switch or an edit renumbers nothing in the reader.
- **The reader** (`crates/app/src/game_reader.rs`): starts the add-on (no window, stderr dropped), reads it on a thread
  of its own, wakes the run loop through one more event in its wait. That wake is not a device's: D14's silent-device
  check ignores it. The add-on's life is `run`'s, the notifier's opposite: it ends when its stdin closes (`run`
  stopped or died), killed after 0.5 s otherwise, at once while a panic unwinds.
- **The fake add-on** (`sidestick fake-addon`, hidden): the hull and the shields as waves, the gear cycling, the seat,
  a loading screen each minute; `--close-after` and `--die-after` for the game closing and the add-on crashing.
  Started by `run` with `SIDESTICK_FAKE_GAME` in a dev build (COMMANDS.md).
- **Numbers**: the session log's minute line `game (last minute): N lines/s, N refused, news to step N ms at worst`;
  `run --stats` shows `game` (news to step) while an add-on talks. The run loop is woken only by a line that changes
  what is fed (a value set to another, a new `hello`, `closed`, a beat ending a silence): the fake add-on's waves
  change at each of its 17 updates a second, so about 17 wakes a second, a real add-on fewer.
- **Not yet**: the game's notification (a log line today: its words with PR 3); a real game's add-on starting with its
  game (later steps).

**Step 1, PR 3: the add-ons' shape, decided**:
1. **SideStick ships alone; each game's add-on is an app of its own**, installed only by those who want it.
   A game's patch breaks its telemetry far more often than the
   core changes: its add-on is updated on its own, nobody else sees it. The wire's version in `hello` keeps the two
   in step; an add-on of another version is the doctor's line ("speaks version 2, this SideStick speaks 1").
2. **The add-ons folder**: one folder SideStick reads, an add-on per subfolder, its list file beside its exe.
   **Every add-on there is a device, shown on home at all times**, as a plugged-in stick is (no "added" step);
   "+ Add device" has a "Get more…" link to our web page, no store in the app. Each add-on's update checked with
   SideStick's.
   **Where**: each add-on ships on its own, so the user places it there first (or "Add or update an add-on…" does it): they
   need to reach the folder, not to find it next to the app.
   So **the folder is `%APPDATA%\SideStick\addons`** (never admin, like everything we
   write, even once an installer puts SideStick in Program Files) and **an "Add-ons folder" button opens it**: in
   "+ Add device" beside "Get more…" (the place to settle with the GUI); the doctor's add-on row opens it too.
3. **Only our own add-ons, recognized by their signature as a device is** (by
   our own signature, the one a device gets in SideStick, not a Microsoft code signature: SideStick stays unsigned).
   SideStick knows our add-ons' signatures; an add-on it doesn't know isn't started (maybe later): an add-on is a program SideStick starts, a door not opened lightly.
4. **Its card behaves as a device's** (colors, outline: the user knows them), with no stethoscope, setup, press to
   find, health or HidHide. **Its lines on the card** (the warning lines a card has): **"Not connected" in orange,
   "Connected" in green**; the quiet reason beside it ("loading"). **Red stays for failures**: the add-on
   crashed, another version, no data from the server on a required one. **Its sketch: [addon-card.html](gui/addon-card.html)**:
   a device card as built, line by line; the game closed is a missing device's
   dashed outline with its line in orange (it never blocks); the brand's line says **"SideStick add-on for 4.5"**, the
   game version it reads, not the add-on's own (the version that matters to the user; its list file gives it).
5. **In a profile, required or optional as a device is** (a profile reading the game's states for LEDs only can leave it optional).
   **Never a block at Switch on**: the add-on connects once its game runs, so after the usual Switch on. **Required =
   loud**: a red flag (the sound today, a voice line once they exist) when it drops mid-game past the 9 s grace, and
   on "no data from the server" (the user asked for it; a server down until further notice, take it out of the
   profile). "Loading" and "paused" never alert. **Optional = silent**: its card's line only.
   **Not connected after the game started** (it failed to start, crashed at once): **postponed** until the real
   servers show what they say (the game running doesn't mean the player is in; a timer is a tricky guess).
6. **The doctor's row, one per add-on: only what it says Off**:
   "off while SideStick runs as admin" and "can't
   start" (red), and a folder SideStick won't run (orange, Delete it), told at Switch on and off, never rebuilt while On.
   **What happens while On goes to the notifications**, a turn of the add-on's own toast, its card saying the same: the
   outage (silent, stopped, no data from the server: required = loud, point 5), and at connect **another version**
   ("too old for this SideStick", "needs a newer SideStick", red, with **Check the web page for updates**, a link to
   our releases page until a live update manager exists), **names it doesn't have** (point 8) and **can't start** (it
   said another signature than its file's), each told once (its game restarting doesn't tell it again). "Waits
   for Star Citizen", "connected" with its quiet reason and "starting it again" are its card's lines only.
7. **A crashing add-on: the window's rule** (the same rule as the main GUI, no new one): started again on our
   own after 3 s, 6 s and 15 s ([DESIGN.md "Reliability"](DESIGN.md#reliability), the window's waits), so a minor crash
   passes inside the 9 s grace without the player noticing (much); after the third, no more: its card's "stopped"
   with Start it again, and the red flag on a required one. Counted per run of its game.
   **The rule for this design**: few rules, few exceptions; reuse one we have before making one, and a
   design that piles up exceptions is a sign to think harder.
8. **A name the add-on doesn't have** ("gear is extended": a typo, a field a patch renamed): the stack or condition
   reading it shows [C13](EDGE_CASES.md#conditions)'s broken look (the name kept, read as off, back by itself once the
   name exists again), checked against the add-on's list file in the editor ("not checked" without the add-on).
   **No go / no-go block** (void, the game starts after Switch on): **a notification says it when the add-on
   connects** (when a profile reading it becomes
   the active one, once per profile; only the active profile's add-ons) ("the profile reads 2 names Star Citizen telemetry doesn't have"), as the version check does, and its
   card: **orange, required or not, no sound** (the add-on as a whole still runs, as a stack
   left on a button a device no longer has).
9. **Conditions picking a game input**: the add-on is one more device in the condition form's list; its states read
   as buttons ("Star Citizen telemetry: gear is deployed"), its values through their zones as an axis's. No new form.
10. **On top of PR 1**: a game device can be a profile member, required or
   optional, never in the missing-device block at Switch on.

**How 3a built it**: the list file is `addon.toml` (format, signature, game, the game version it reads, its exe,
its values and states with their names; a state may say `plain = true`, its values then read alone in a game state's
entry, and `game_states_only = true`, left out of the actions page's list unless a stack reads it; the file may give
its game's `short` name for the card's line, "Add-on for MSFS 2020": MSFS's category, "Helicopter"), the wire unchanged. A profile lists a game as `[[game]] name = "…"` with
`optional = true` as a device's; reading a game input is enough to need it. Each add-on has its own reader; one
supervisor thread starts and restarts them, never the run loop. The restart count resets when its game says `closed`
or after 60 s running without a crash; a crash with the game closed counts. **One red flag per outage** on a required
add-on: silent past the grace, stopped or no data, whichever comes first. **An outage ends after a calm minute of
talking** (the restart count's 60 s, one number for "it's fine
again"), so a crash series or a flapping server is one outage. **Its "stopped" is the same toast's next turn, with no
second sound** (in game the sound is the only channel and it played already). A spawn that fails counts as
a crash (an antivirus holding a fresh exe a moment); only an exe gone, a file that doesn't read or a wrong signature
are broken for good. Also: **the list closes at the first `set` or `beat`** (a later `value` or
`state` is refused) and the connect checks run then; **only add-ons a loaded profile uses start**; **a `hello` with
another signature than its file's** ends the add-on (never fed); **the exe is a bare name in its own folder, no
arguments**; the add-ons folder isn't backed up (programs, not settings).
**Never as administrator** (SideStick already warns it shouldn't run as admin): while SideStick runs elevated, no add-on starts (a program from a
folder the user can write would run with admin rights), and its card and the doctor's row say why (3b).
**3b's open points**: the card's band and the doctor's row for the states the sketch doesn't
draw: **restarting** after a crash, orange "Starting it again…"; **SideStick runs as admin**, red "Off while SideStick
runs as admin"; **its exe gone or not ours**, red "Can't start" with a link opening the add-ons folder. **A folder
SideStick won't run** (not ours, its file broken, a signature claimed twice): an orange row in the doctor naming it, no card,
with **Delete it** (to the Recycle Bin) and "Open the add-ons folder" (it most likely got there
by mistake). **"Too old" and "needs a newer
SideStick"** say "check the web page for updates", a link to our releases page, until a live update manager exists.
**How PR 3 built the GUI**: the GUI's copy of a profile numbers each add-on's inputs in its `addon.toml` order
(values, then each state's values), the profile's other names after, so a save never renumbers the view; **one numbering**: the engine's copy is numbered
the same way, from the add-ons folder as home read it at Switch on, and a live edit hands the engine home's own copy;
only what the profile reads is fed (`Profile::game_reads`, worked out at a load, a switch or an edit), so the cost
measured below holds. The engine sends the device view what each add-on says **by name**, only while that view is in front. **An add-on in the profile gets a tab**
(P22: its card's ⊕ adds it, a used card opens it), its names "not checked" when it isn't on this PC. A
name its list doesn't have: grayed with "not in its list" on its line, its condition row red. The condition menus list
a profile's add-on's **States** (every state's value, not only the ones with a stack). A stack or a condition on an add-on the
profile didn't read yet adds its game to the profile at the save. Still "Button n" for a game state in a few places
off the device view (a light's share text, the "used by" lists, the parked lines on home): a follow-up.
The add-on's color and name (the cog's Color… and Rename…) are kept in
`bindings.toml` by its signature, as a device's by its ID.
An add-on not connected keeps its color and solid outline (its game closed
is the usual case), its color given on first sight; **faint diagonal stripes** (`theme::addon_stripes`) mark everything
an add-on makes, its card now, its modes when they come; a folder not run is orange with **Delete it** (to the Recycle
Bin).

**Maybe-later: add-ons running while Off** (likely parked): live game
data with SideStick Off, as a stick's axes show Off, to test a setup without switching On. Against it: an
add-on's data exists only while its game runs, and then the player flies, so is On; On already gives live data (live
edit, PR 3's device view on click, the card's line); the add-on would pass between the window and the engine at each
Switch on and off without restarting or two copies talking to the game, the trickiest kind of code for a rare moment.
If real flights keep asking for it, it comes back with what they taught.

**The cost with an add-on, and the doctor kept for Off**:
rather than rebuilding the doctor's add-on facts every 100 ms while On, **live add-on events go to the notification stack** (the outage already does; another
version, missing names and can't start at connect get their own notification, words on the card), **the doctor keeps
what it says Off** (can't start, as admin, a folder to delete), told at Switch on and off only. **A cost that grows fast
while nothing happens means a design problem**, so it was measured.
**Measured** (a release build with debug assertions, the fake
running only in a dev build): no add-on 5.4 to 6.1 % CPU; the add-on running, the profile reading nothing from it,
4.8 to 5.2 %; the profile reading its hull (a zone) and gear (a condition), 6.7 to 7.6 %, thinking 0.01 ms in all three
(the add-on's own process not counted, runs about ±1 point apart). **In release the add-on costs about a point at
most**: the debug build's 5 points were unoptimized code, not a design problem. The
doctor's add-on facts are the add-ons' state at Switch on (as admin, can't start), never rebuilt while On; at connect,
another version, names it doesn't have and a start refused are a notification (`AddonTrouble`, once each, a turn of
the add-on's own toast, the doctor's words and levels, the sound on a required one's red only), its home the bell; the
card's missing names are worked out at connect and on a profile change, not twice a second. After: 6.1 to 7.5 %, the
same. A step for each game line stays: the steps run at least 50 a second already, and thinking is 0.01 ms.

### Output to the game: the planning pass

Point 8 above made concrete. **Game-agnostic** (8b): MSFS is the first
example, the words are any game's.

1. **A game output works as vJoy's, not in vJoy's**: **"+ Add" gets an entry under the add-on's name**
   ("MSFS", beside "vJoy button", "Key"…), and the output line's menu ("vJoy 1 X" today, [DESIGN.md "GUI", the stack
   editor](DESIGN.md#gui)) gets **a category per add-on, its short name** ("MSFS"), beside vJoy 1 and vJoy 2:
   the add-on's list by category, then "Your names" (A to Z), then "Type a name…" (the catalogue's field, below). A
   button sees only commands, an axis only values with a range; **an axis or a value the profile already drives is
   grayed** but can be picked, as vJoy's (two writers fight, K10); **a command never** (the gear on two buttons is
   normal) ([docs/gui/game-output-menu.html](gui/game-output-menu.html), validated). A lost add-on, loops and the guide (the vJoy way shown first) as point 8 says.
2. **A button sends one command**, and **it says when it's sent**,
   on the press, on the release or both (a "GEAR TOGGLE" on press and release), with its presses (short, long) and macro
   steps; **no "How it acts"** for a command (held, the clicks and inverted would
   only repeat "Sends", a toggle would send every second press). **Two commands
   (deploy, retract) are a cycle**, not a button output: row 1 one, row 2 the other, synced to the game if it reads the
   state ([DESIGN.md "The cycle"](DESIGN.md#the-cycle)).
3. **What doesn't carry is a hold's duration**: an event has no "held". The
   add-on marks each command in its list, and SideStick reads the mark, no setting for
   the user:
   - **a one-shot** (most events): one send;
   - **"while held"** (MSFS's brakes, a trim wheel: **measured**, the send probe, 2026-12-20: one `BRAKES` gives 3 %
     and falls back to 0 in about 0.3 s, one every 100 ms builds to 66 %, so **the repeat rate is the braking force**;
     one `ELEV_TRIM_UP` is one step of 0.0005 rad): repeated at the game's rate until the release. **Where the game
     has an axis for it, a holdable on that axis beats a repeat** (for the catalogue: "Brakes" as
     `AXIS_LEFT_BRAKE_SET` and `AXIS_RIGHT_BRAKE_SET` full on press, rest on release: full braking at once, no rate;
     **agreed as the stand-in**). **Later, a value command**: MSFS's repeat lets one input be driven by a
     key or an axis; ours does it with no rate: "Brakes" listed once as an axis value, an axis drives it over its range, a
     button at a fixed level while held (full by default), rest on release (point 3's "a value"));
   - **"holdable"** (the game's own start and stop, as some of Star Citizen's SDK actions): the press sends the start,
     the release the stop, a vJoy button's behavior;
   - **a value**: fixed, or a step (+/-) for a button; a range for an axis.
4. **Axes in the first step**. **Our curve applies** (it's in the stack, before any output); **the sim's own curve doesn't** (its
   sensitivity sliders belong to a device binding; **measured**, the send probe, 2026-12-20: `AXIS_ELEVATOR_SET` and
   `ELEVATOR_SET` read back on a straight line, no point off it; the elevator reads the other way round, sent down
   reads up: **a direction per axis**, a fact in the catalogue, never one rule for all), which suits us (we encourage
   SideStick's own). Sent **only on a change, never faster than the game reads** (a game reads its inputs once a
   frame, vJoy's included: vJoy isn't faster), the last value always sent. **Measured** (the send probe, 2026-12-20, MSFS 2020 on the ground): the sim's data
   comes about every 3.8 ms (260 frames a second); at 50, 200 and 1,000 sends a second nothing queues, the last value
   shows 1 frame after; the sim smooths the elevator itself (more values shown than sent at 50 a second). So the pace
   is for our CPU, not the sim: the add-on sends at most once a sim frame.
   **vJoy or a game output for an axis**, the same smoothness; vJoy: the sim's binding, any game (and **Star Citizen's
   axes are vJoy only**: its SDK takes no axis, **to check** in CIG's docs); the game output: nothing to bind in the sim, the setup in the
   profile, values with no axis binding (a heading bug, a trim wheel: an encoder's case, ["Encoder to axis"](#encoder-to-axis-steps-driving-an-axis)). A vJoy axis and a game output on
   the same control fight: [K10](EDGE_CASES.md#output-risks), open.
5. **A maker's limits in the menu (8c): grayed, the reason on hover**, never hidden. Star Citizen, the test of
   [CIG's rule 1](#star-citizens-telemetry-reading-the-game) ("who decided that something happens now"):
   - **allowed**: on a press or a release, **in a macro started by a press** (timed steps: the player's own decision
     played out), with a condition read at the press;
   - **grayed**: after a wait on the game in a macro (**in Star Citizen a wait on the game drives LEDs only**, never
     actions), on an input of the game's own (a zone on the shields), from a condition with no press, **on a
     repeat or an auto-fire**: "Star Citizen allows no repeats from its add-on: use a vJoy button for this".
   **Why vJoy may repeat and the SDK may not**:
   CIG's terms govern their SDK, where SideStick is a guest with a key that can be taken back; a vJoy button on repeat
   is any macro tool's (a scanner blip every 4.5 s, for a ship with no lamp on a planet's dark side), the
   player's own business. The guide says so. A limit set up around the menu (a repeat turned on later, a hand-edited
   file): [K9](EDGE_CASES.md#output-risks), open.
6. **The waits on the game come right after this module**, their own step: a macro today is a fixed timeline,
   a wait makes it open-ended (point 4 of the shape, the waits' review above).
7. **The rest**: the wire (a line per command,
   never awaited on the hot path), a lost add-on and loops as vJoy's, SimConnect's side. Settled in the
   review below.

*The three performance questions*: (1) a game output runs where a vJoy output runs, on every update: the benchmark
profiles get one; (2) a send is a channel to the add-on's thread, no wait on the hot path: commands sent and dropped by
the cap in `run --stats`; (3) no budget change.

**The review**, read against the engine as built (its open questions are decided at its end). Sound overall: a game output as a new kind of target fits everywhere a vJoy button fits (buttons,
macros, cycles) with little new. What to settle:
1. **Who picks "on", "off" or both** (point 2 against point 3; **Decided**). Point 2 says a command sends on
   the output turning on, off or both; point 3 says the user gets no setting. Proposal: **on by default**, "on and
   off" picked in the output row for a command the add-on doesn't mark (the "GEAR TOGGLE" on a two-way switch); a
   holdable is start on, stop off by its mark. What a toggle behavior does then: each "on" sends, the "off" sends
   nothing (a one-shot toggled sends every second press): to say in the guide.
2. **A command is an event, not a level**. vJoy's outputs are levels: two actions holding one vJoy
   button merge into one "held". Two actions sending one command must send twice, never merge. Proposal:
   `Target::Game(command)` in the macro's targets, its sends worked out **like the wheel's steps** (each tap started
   between the last step and now sends once, `Macro::at`'s `from`), so a late wake never loses one. A tap's hold length
   means nothing to a one-shot (it sends at the tap's start); to a holdable it's the time between start and stop.
3. **Nothing a player sends is ever dropped**. Point 3's "dropped by the cap" holds for axes only: an
   axis value is replaced by the next (the last always sent); a one-shot, a holdable's stop or a cycle's row must reach
   the add-on, or something stays stuck in the game. The breaker (the six points, point 4) cuts game-fired paths only.
4. **Axes: a slot, not a queue**. A stick at 600 updates a second shouldn't mean 600 sends. Proposal:
   one latest-value slot per game axis, the add-on's writer thread taking it at the game's rate, **the add-on pacing
   it** (it knows its game's frame: game-agnostic, nothing to measure on our side). The last value always goes, with
   no wake of the engine's.
5. **"While held" repeated by the add-on**. The engine sends start and stop, the add-on repeats at its
   game's rate (the same knowledge as 4). The hot path stays one send per edge; Star Citizen's add-on never marks one.
6. **The fail-safe**: [K11](EDGE_CASES.md#output-risks), open. A holdable started gets its stop at Off, a switch and a
   panic's unwind; the add-on stops what it started when its stdin closes. **A game axis output at Off**: stays where
   it was, or back to a neutral the add-on declares? Decided below.
7. **The wire** (version 2): stdin is only open to `typed_names` add-ons today. Proposal: the add-on's `addon.toml`
   says `commands = true` (or the list holds commands); lines `send <key> [value]`, `start <key>` / `stop <key>`,
   `axis <key> <value>`; answers `unknown <key>` and `refused <key> <why>`, each a notification once (as a missing
   name). **Measured** (the send probe, rerun 2026-12-20 with every exception printed): MSFS refuses an unknown
   event **at the map** (exception 7, name unrecognized, naming the map's send), then its group (3) and each send (1):
   **the add-on checks every command it's asked for at connect** and answers `unknown <key>` before any press. An add-on of version 1 with a profile sending to it: the output reads missing, as a name its list lacks.
8. **A step (+/-)**: whose is the current value? Proposal: the add-on's (`step <key> +1`): the game knows where COM1
   is, we don't, and a second app or the mouse may have moved it.
9. **Outputs grayed when already driven** (point 1): right for an axis or a value (two writers fight: K10), wrong for
   a command (the gear on two buttons is normal). Proposal: commands never grayed. Decided below.
10. **Values on a target**: `Target` is `Eq`, `Hash` and `Ord` (macros and cycles compare them); a value command
   stores its value as a decimal string or fixed-point, never a float.
11. **Marks for "Type a name"'d commands**: the add-on can't mark a name it doesn't list. Proposal: one-shot, the form
   offering "holdable" and "while held" as the unit choice does. Decided below.
12. **The three performance questions**: agreed, with 3 and 4 above: one channel send per edge, axes through the slot;
   `run --stats` counts sends and refusals, never "dropped".
13. **8b**: points 3 ("MSFS's brakes") and 4 ("the sim's own curve") name MSFS as examples, fine; the build names
   none in the core.
**Decided**, all four as proposed: (1) **on the press by default**, "on press and release" and
"on release" picked in its editor's "Sends"; (6) **a game axis at Off goes to its rest, as vJoy's** (DESIGN.md: vJoy's axes glide to rest at Off, the low end for a one-sided one), the add-on declaring each
axis's rest, [K11](EDGE_CASES.md#output-risks) agreed; (9) **commands never grayed**; (11) **a typed command's mark
offered in the form** (one-shot by default, "holdable" and "while held" as the unit choice is).
**Checked in MSFS**: (a) its "Essentials" flag: **looked for**, the tag `main` given by the engine, in no file of the
install folder (point 10 of the catalogue); (b) **done**, the send probe (points 3 and 4 above).

**As built, the core**: a button action `to = { game = "msfs", command = "gear_toggle" }`, `send = "on-and-off"` or `"on-release"` (no "How it
acts" in its editor; a hand-written toggle or pulse still plays);
in the engine an event on the action's output edges (`Outputs::game`, a place in
`Evaluator::commands` worked out at load), never merged, **never sent on an edge nobody made** (the first step, a device
back, a new profile or edit, a mode entered held, its device gone); **the "off" of an "on" that went out always follows
it** (its mode left, its conditions false meanwhile). A command's add-on is the profile's as a game input's (started,
`[[game]]` at the save), and a game input never sends one. `addon.toml` **format 5**: `[[command]]` with `key`,
`name`, `mark` ("one-shot", "holdable", "while-held"), an optional `range` (a value command, later) and `essential`. The
wire: `send <key>` on the add-on's stdin; `unknown <key>` back for a command its game doesn't know (checked at connect);
with the version still 1, as `typed_names` was (an old add-on ignores the line: the app checks the list before sending).
`takes_commands`: the add-on alive, its list said, not closed; quiet takes it too ([K12](EDGE_CASES.md#output-risks),
agreed: the game decides). A typed command (a name of the user's, not a key) gets its own field then (`name = "…"` beside `game`), never in
`command`.
**As built, MSFS** (tested in MSFS 2020): the add-on's
first twelve commands (`list.rs` `COMMANDS`, its `addon.toml` format 5 the same: a test): the gear (toggle, up, down),
the flaps (a notch down, up), the parking brake, the lights (landing, taxi, navigation, beacon, strobes), the autopilot,
by category. Named to the sim at each connect (`MapClientEventToSimEvent`; one it refuses, exception 7, said `unknown
<key>` once): all twelve known to MSFS 2020. `send <key>` on its stdin: `TransmitClientEvent` at once, our group at the
highest priority. The landing lights and the parking brake toggled from a WarBRD button; paused, the parking brake
toggled at the unpause (K12). Names in our words.

**As built, the GUI**: **"+ Add" ›
the add-on (its short name) › its commands** (**only the add-ons the profile uses**: one it reads, sends to or lists, `[[game]]`:
its card's ⊕ on home adds one), by category when its list has `category` (format 5, optional), only
what a button sends now (one-shots with no range). The editor, titled with the add-on's name: **Command** (its list)
and **Sends**: *On press* (the default), *On release* (`send = "on-release"`, new), *On press and release*; **no "How it
acts" for a command** (held, the clicks and inverted only repeated "Sends", a toggle sent every
second press; a hand-written one stays and shows on the line), *Which presses* kept (a short and a long press, two
commands). The line: "Fake game · Toggle the lights", "on press and release"; never "already driven"; the summary
counts "game commands". **A zone's first action too**: "+ Add" ›
"Zone" › the add-on › a command makes the zone with the command in its own stack, sent as the stick enters it
(`StackEdit::AddZoneGame`; never on a game's own input). **The output line's menu** of the sketch (`vJoy 1 ›`, `MSFS ›` on every button's line) **not
built**: no button's line has a menu today, so it changes every vJoy button's line too. **Parked**:
moving an action to another output is deleting it and
adding it again.

**As built, the app**: **a writer thread per add-on** owns its stdin
(`watch` lines and commands alike, never interleaved; a full pipe never blocks the run loop or the supervisor, whose 100 ms
tick was too slow for a press). A stepped update hands its `Outputs::game` to `Addons::send`; each command goes out or is
**dropped and counted** (`command::verdict`: not in its add-on's list, unknown to its game, the add-on gone, silent or
closed; no add-on at all), a drop said once per command and reason in the session log, `run --stats` and the minute
line counting both. **Two felt behaviors**: a command goes out **whatever window is in front**
(the add-on talks to its game; keys only to it in front), and **a drop tells the user nothing yet** (a notification
once, with the GUI). The fake game turns its `lights` on and off at `send lights_toggle` and says it doesn't know
`missing`.

**As built, the axes' core**: an axis action `to = { game = "msfs", game_axis = "throttle" }`, with every axis setting (range, deadzone, curve,
invert, smoothing, a part, a preset) as a vJoy axis's: `ActionKind::Axis`'s target is now a vJoy axis or a game's axis
(`AxisTarget`), so everything that reads an axis action's setup (the curve editor, presets, shared conditions, the "never
drives" finding) takes a game axis as it is, and only vJoy's own places (vJoy's checks, the pre-map, the swap) skip it.
**A game axis is a level, not an event** (unlike a command): `Outputs::game_axes` holds every game axis's value at each
step, -1 to 1, and **the add-on's writer sends only a change** (the app's step). Why a level: the step skip keeps it
for free; an add-on reconnecting gets the current value with no input change; the rest at Off and at a switch goes out
with no input change. The same path as vJoy's axes (`drive_axes`): the last live action wins (C10), a change of driver
eases (C2), an axis an earlier profile drove eases to its rest and stays, **the rest the add-on's** (K11), never
"one-sided": a throttle mapped centered still rests at idle. `addon.toml` **format 6**: `[[axis]]` with `key`, `name`,
an optional `category` and `rest` (-1 to 1, default 0). **The wire's value is -1 to 1** (`axis <key> <value>`, 5
decimals): the add-on owns its game's range and direction (MSFS's elevator reads the other way round), so **a stick
mapped straight acts as the game's own binding of it would**, our invert for the rest. Game axes are numbered by the
engine once, in the order any profile first drove them (`Evaluator::game_axes`, never shrinking), their rests set from
the add-ons at Switch on (`set_game_rests`). An axis action reads only a device's axis or a merge, so no game input can
drive a game axis (no loop through one).
**As built, the axes' app**: **a latest-value slot per game
axis** on each add-on (`game_axes.rs`, `AxisSlots`): the run loop puts each stepped update's values there (quantized to
the wire's 5 decimals, so noise below it is no change), and the add-on's writer thread is woken **once per batch** (one
message while one is on its way, never one per value). It writes the latest value of each axis that changed, after the
commands queued before it (one writer, one order); a command is never dropped for an axis. A full pipe blocks the writer
only, never the run loop: the slots keep being replaced meanwhile. An add-on started again gets every value again.
**At a clean Off** the supervisor glides every axis it drove to its rest over a handover (150 ms, as vJoy's axes: it felt snappy without it) before closing its stdin (the session log says it); an add-on applies them only if it reads its stdin to the end before it stops, and **rests the axes it
set itself when its stdin closes** (K11: a crash of SideStick): the MSFS add-on's step (the fake exits at once). An add-on
no profile uses any more (a switch) may close before its axes' ease ends: its own rest covers it. **A panic** leaves the add-ons running: our process ending closes
their stdin and each rests its axes (K11 met for axes). A game restarted while its add-on runs gets no value from SideStick until the next change (the
add-on keeps the latest and sends it at connect: its step); an add-on started again gets every value again, the rest
of an axis an earlier profile left included. Axes never driven
are never sent (the user's own binding in the game stays). An axis its add-on doesn't list is never sent, said once.
`run --stats` shows `axes N sent`, the minute line `N axis values sent`; the lines aren't logged one by one. Each axis is routed to its add-on and slot once per profile (a switch, an edit): a step
writes by place, a lock and a compare per axis. The fake
game takes `axis throttle <value>` and says it back as `throttle-now` (0 to 100), its list format 6 with two axes.
**As built, the axes in MSFS**: the add-on's four axes (`list.rs` `AXES`,
its `addon.toml` format 6 the same: a test): **Throttle** (`THROTTLE_AXIS_SET_EX1`: `AXIS_THROTTLE_SET` moves an A320neo's engines but not its levers; rest idle), **Ailerons**, **Elevator**,
**Rudder** (`AXIS_AILERONS_SET`, `AXIS_ELEVATOR_SET`, `AXIS_RUDDER_SET`, rest centered). Each declares the event's values
at SideStick's -1 and +1, so **direction is a per-axis fact** (point 4): set by the test rounds below (the ailerons reversed, the elevator
straight: the send probe's elevator readback, sent down it reads up, isn't the stick's feel, and the feel decides), so a stick mapped
straight acts as the sim's own binding (forward: nose down). The throttle's range
(-16383 to 16383 as the axis events take, the docs' page says 0 to 16383) and the ailerons' and rudder's direction
**settled by the probe's new part 6** (`--send-check`) and the test rounds, below. `axis <key> <value>` kept as the latest per
axis, **sent at most once every 4 ms** (about a sim frame, 3.8 ms measured; the sim's data comes only on a change, so
no frame clock: the add-on's own), the last always sent; every value again at each connect (a sim restarted) and each aircraft or flight loaded; an axis the sim refuses at its map
is never sent. **The pace is still to measure**: a fixed 4 ms is several sends a frame in flight (fewer
frames than on the ground), and Windows' wait may hold the last value up to about 16 ms; the add-on's CPU on a sweep says
if it matters. **K11**:
our stdin closing (SideStick stopped or crashed), every axis we set goes to its rest before we end, its log saying so;
its session closed before it ends; the end waits for nothing (500 ms at most). **The test rounds** (2026-12-20, MSFS 2020, a
C172 on the ground): the probe's part 6 and `--axes-only` (slow, for the eyes) showed `AXIS_THROTTLE_SET` takes -16383
(idle) to 16383, straight, whatever the docs' page says; by feel with sticks mapped straight, **the ailerons reversed, the
elevator and the rudder straight** (a twist's direction depends on the stick: `invert = true`).
Curves and invert apply as on a vJoy axis; no fight seen with SideStick holding the vJoy devices at neutral;
Off and a Ctrl+C both rest the axes (Off glides, 150 ms as vJoy's: still quite harsh but ok).
**As built, the axes' GUI**: **"+ Add" on an axis › the add-on (its short
name) › its axes**, by category when its list has them, beside "Single axis" and "Split"; **an axis the profile already
drives is dimmed**, "Already driven in this profile: two outputs fight if both are active at once" on hover (the other may be in a mode never active with this one), still free to pick
(point 1, K10). Picked, it's added as "Single axis" is (no editor at once); its editor is titled with it ("MSFS · Throttle"), its
curve, deadzones and presets as a vJoy axis's. "Now active" and "always wins" / "never drives" (C10) on it as on a vJoy
axis. The line and the summary name it ("MSFS · Throttle", "1 game axis"); two actions on one game axis show
as driven twice, as on a vJoy axis. A button's "+ Add" lists only add-ons with commands, an axis's only those with axes.
Not built: the output line's menu to move an action to another game axis (as the vJoy picker does): parked with the
sketch's output-line menu (delete and add again).

**A command typed by hand** (point 11: **kept per PC as a read name is**, not in the
action only: more consistent and a read key could be a push key). **As built**:
- **One list**: a name of the user's is read or sent, in `bindings.toml`'s `[[addon.typed]]` either way; one that sends
  says `sends = "event"` (no unit, values or range). The same name both ways is refused as taken for now: **pushing
  into a name that is read** (an `L:` lever set to 2) is a **value command**, not built; `sends = "value"` is the room
  left for it (one entry, both ways: catalogue point 9). An older build reads a `sends` entry as a plain read name (its
  game says unknown: orange), never worse.
- **The action**: `to = { game = "msfs", name = "GEAR_TOGGLE" }` (`name`, never `command`), a one-shot (**no mark
  offered**: held commands aren't built; an event that takes a number gets 0). A profile carries the commands it sends
  in its `[[typed]]` copies, as it does what it reads, so "Add it" works on another PC.
- **The wire**: SideStick gives it a key as a read name's (`typed-4`) and tells the add-on `map typed-4 GEAR_TOGGLE`
  (named to the game, never sent by the map), then `send typed-4`; `unknown typed-4` back when the game refuses it,
  `forget typed-4` when it's gone. Only to an add-on whose `addon.toml` says `typed_commands = true` (**format 7**, needs
  `typed_names`); MSFS maps it as its twelve (exception 7 at the map for an unknown event), the fake knows
  `FAKE_LIGHTS_TOGGLE`.
- **The GUI**: "+ Add" on a button › the add-on › its commands, a divider, **"Your names ›"** (A to Z) and **"Type a
  name…"**: the form, on any page, a name only ("A command of your own"; no "Reads as", no unit, no catalogue list yet);
  added, the command lands on that button (sent on the press). The add-on's page lists them under **"Your commands"**,
  each with its pen and bin; "Sent by …" in the bin's question and the form, a rename followed by every button sending
  it (parked stacks too). The editor's Command list has them under a divider.
- **Not yet**: a zone's "+ Add" › the add-on offers no typed command; a command the game refused isn't marked on its
  button's line (the listed ones aren't either: for both, later); the catalogue's commands (the next step).
- **No mark offered for a typed command** until held
  commands are built (the form's mark, output point 11, comes with them). **Going back to build 11** after using typed
  commands is a line in build 12's change log, not a new shape (build 11 reads `sends = "event"` as a plain read name,
  its next save drops the `sends`, so the buttons sending it lose it).
- **"Rename" beside the action editor's Command list** when the button sends one of
  the user's commands (a real button there, not a pen on every entry of the list): the add-on page's form, over the
  editor; every button follows, the open editor too (Cancel never puts the old name back). The form asks a command as
  one (`map`), never watched as a name to read. **An add-on removed from a profile while buttons send its commands**:
  [P22](EDGE_CASES.md#profiles-and-executables), planned (as P16).

### Held commands: the planning pass

The rest of "Output to the game" point 3, before the waits (**all commands built at
once**, held ones, one-shots in macros and cycles). Already decided: the add-on marks each command one-shot, "while
held" (the add-on repeats it at its game's rate) or "holdable" (the game's own start and stop); a typed command's mark
picked in its form; [K11](EDGE_CASES.md#output-risks)'s stops at Off, a switch and a crash. **Five calls**:
1. **The editor**: no "Sends" for a held command (on press, on release or both mean nothing to it); its line says
   "held: starts on press, stops on release".
2. **Two buttons holding one held command** (the brakes on the stick and on a pedal): **a level, as a vJoy button's**:
   started by the first, stopped when the last one is let go. **One-shots never merge**: two presses always send twice
   (the review of output, point 2).
3. **In a macro**, a command follows its step's length as a vJoy button does: a one-shot sends once at the step's start,
   a holdable starts with the step and stops at its end, "while held" repeats for the step's length; **in a "held
   while" group, held as long as the button is**.
4. **In a cycle: one-shots only** (a row is a position, gear up or down; a held command there means nothing).
5. **Star Citizen's holdables**: held by the player's own button, or as a step of a macro started by a press, **allowed**
   (the player's decision played out, CIG's rule 1); a stop after a wait on the game grayed, as point 5 of "Output to
   the game" ([K9](EDGE_CASES.md#output-risks) checks it in the engine).

*The three performance questions*: (1) on every update as a vJoy button is: the "level" of point 2 is a count per held
command, worked out with the outputs, the benchmark profiles get one; (2) no new thread, wait or I/O (the add-on repeats
"while held"); (3) no budget change.

### Value commands: the planning pass

The last piece of the MSFS add-on's v1.0 (output point 3's "a value", typed commands' `sends = "value"`, `addon.toml`'s
`range`). **A value command is one entry with a range** ("Brakes" 0 to 100 %, a flaps lever 0 to 3, an `L:` lever 0 to 2):
the add-on turns the value into its game's events (both brake axes for "Brakes"). **An axis drives it over its range**
(our curve first, as any axis output). **Decided**:
1. **A button does either, chosen per action**: **"Hold at"** a level while held, back to rest on release (the brakes at
   60 %; full by default), or **"Set to"** a value that stays (the flaps to 2). A cycle row can "Set to" (the
   three-position lever's sync).
2. **Two drivers on one value** (the pedals' brake axis and a "full brakes" button): **the button wins while held**, the
   axis takes back on release, as a vJoy button over an axis; never grayed (K10 is for two axes).

3. **"Step", a button's third choice**: a press or an
   encoder's click moves the value by the user's own step ("pitch trim +0.2 %"), held repeats. **The sim owns the
   value** (a command is assigned to avoid using the mouse): each step reads where the game's value is
   now and adds the step, SideStick keeps no copy, so the autopilot or the mouse is never undone. So a stepped value
   command is read and sent (one entry both ways: typed commands' `sends = "value"`, catalogue point 9). Any device's
   buttons or encoder: a pitch trim unusable otherwise is solved here.
4. **The stepper, one piece reused**: in the core, it knows the step's size on encoder to axis's
   scale and the held repeat, and moves *a* value
   by one step, whoever owns it. **Two users**: "Step" now (the value read from the game), [encoder to
   axis](#encoder-to-axis-steps-driving-an-axis) later (SideStick's own value, for vJoy,
   the zones and the conditions), still planned with the Loupedeck's work and opened to every device once solid. **A
   faster-spin curve**, if it's missed one day (not in the first version: encoder to axis point 3), is the stepper's, added once for both. Nothing built now is replaced later.

**Data before design**. Readings
(1,191) and one-shot commands (1,402) are solid; **the 436 values are not**: marked by their names (the docs' parameter
column unreliable), only the `AXIS_…` range checked (-16383 to 16383), the `…_SET` ones varying (a flaps index, feet,
radio frequencies and the transponder in coded numbers, where a range isn't even enough). So, before value commands'
design, the stepper and the catalogue window:
1. **Each value paired with its reading** (the variable showing the result: `FLAPS_SET` and the flaps handle's index):
   the variable's unit says what the number means, and "Step" reads it back anyway. A value command is the pair.
2. **A measuring probe** (the send probe's next step, run in MSFS, vJoy and HidHide untouched): per
   value, a few numbers sent, the paired variable read back; **a table of our own measurements**, facts only (works,
   its range, its coding, or not). **On a big airliner** (the most systems at once), **the sim's own first**
   (a study-level add-on aircraft often ignores the SDK's events for its own, so it measures itself, not
   the SDK). **The sim's default aircraft**: the A320neo, the most complete default airliner, then the 747 or the 787 for what it lacks; an add-on aircraft through a tester later, to see how far it strays.
3. **The user's own tool for the rest** (the SDK's unknowns and boutique aircraft): in the
   catalogue, a value's **range** and **a table of named positions** (flaps "UP, 1, 5, 15") set by the user, per PC,
   over ours; with **"Try it"**: send a number, see what the sim reads back (the probe, in the window). The measured
   ones ship as defaults; a coded value (frequencies) stays ours, never the user's to work out.
The scope of v1.0's values comes from the table.

**Not yet planned** (the next pass): the editor's words for the three choices, the file's shape,
a stepped value when the game is quiet or the read is stale, the step's ends (clamped at the range), the three
performance questions.

**The review of "Step" and the stepper** (read against the add-on as built):
1. **Read, then add, from SideStick loses steps.** The add-on sends a number at most about 17 times a second, a small
   change ignored, its settled value after about a second ("The MSFS add-on, its first step", the rate). A press goes out, the sim
   moves at its next frame, the read comes back 50 to 100 ms later, maybe not at all for a trim step under the small
   change. An encoder spun at 10 clicks a second or a held repeat steps again from the old value: clicks lost, a trim
   that sticks. Two ways out:
   - **(a) The add-on applies the step** (proposal): SideStick sends `step <key> <amount>`, the add-on adds it to its
     own latest value (read every sim frame, no cap or small change on its side) and sends the result, clamped at
     the range. The sim still owns the value (the autopilot or the mouse seen at once); no round trip; nothing
     SideStick has to guess. A new wire verb, game-agnostic (an SC add-on would take it too).
   - (b) SideStick steps from its last target while the read hasn't caught up (a short-lived copy), the read winning
     after a pause. It works but it's a copy after all, the thing point 3 rules out, with a timing to tune.
2. **So the stepper splits in two, both reused**: **the core says how much** (the scale "a full sweep takes N clicks"
   or "N seconds end to end", the faster-spin curve later, the held repeat's ticks); **the value's owner applies it**:
   SideStick itself for encoder to axis (its own value), the add-on for "Step". Nothing built for one is replaced for
   the other.
3. **The held repeat** ticks in the engine (its timer, `next_change`, as a pulse), each tick sending a step: about 20
   wakes a second only while held, nothing otherwise. Not the add-on's own "while held" repeat: the curve over the time
   held is the stepper's.
4. **What a step needs from the data**: the event that sets the value, **the variable that reads it** and how one maps
   to the other (`AXIS_ELEV_TRIM_SET` takes -16383 to 16383, `ELEVATOR TRIM PCT` reads -1 to 1), plus the range for
   the scale and the ends. That's the measuring probe's pairing and table ("Data before design"): **"Step" waits for
   it as value commands do**. A value with no reading paired can't be stepped: not offered.
5. **The game quiet or away**: the add-on drops a step while its game is paused or in a menu, as it holds its "while
   held" repeats; away, nothing to send to (P22). Never stored to play later.
6. **An axis and a "Step" button on one value**: the axis sends only when it moves, so the last one wins, the axis
   taking back at its next move. Fine for a trim (a button stepping while the axis rests). Same as value commands'
   call 2 for "Hold at", without a "while held".
7. **A heading (0 to 359) at the user's step**: encoder to axis stops at its ends (point 6
   there), the wrap through the game's own step. But "Step" on `HEADING_BUG_SET` with the user's 5° would stop at 359.
**Decided**: **no wrap by default, wrapping an option** offered only on a value marked as going round (the second
   pass, point 6), the add-on wrapping at the range's ends.
8. **Performance**: (1) nothing on every update, a step only on a click, a press or a held tick; (2) no new thread or
   I/O: one wire line per step, the timer's wakes only while held; (3) the budget unchanged.

**The review of the measuring probe** (counted on `catalogue.toml`):
1. **The pairing, counted by the names' words** (`AXIS_`, `_SET`, `_EX1`, numbers dropped, `ELEV` read `ELEVATOR`,
   `AP` `AUTOPILOT`…): of the 436 values, **135 have one reading** whose name holds every word (`AP_PITCH_REF_SET` →
   `AUTOPILOT PITCH HOLD REF`), **93 several** (`KOHLSMAN_SET`: the baro in inches, millibars or standard) and
   **208 none** (`AP_PANEL_HEADING_SET`, `AP_N1_REF_SET`). So **about a third pair by a rule, the rest
   by hand**: the pairing is a file of ours (facts: an event, its reading, its unit), written for the values we measure,
   never guessed at run time.
2. **Measure a list, not all 436**: a user's catalogue holds tens of controls, so v1.0's values are
   the ones pilots map: the trims (three axes), flaps, spoilers, brakes, the throttles, mixture and propeller, the
   autopilot's heading, altitude, speed and vertical speed, the baro, the radios and the transponder: **about 50**,
   paired by hand. The rest stay unmeasured: shown with "not measured", the user's own range and "Try it" (point 3 of
   "Data before design") covering them.
3. **A settable reading is another way in**: 354 of the 1,191 readings are marked settable in the SDK, so SimConnect
   can set the variable itself (read and written as one: no pairing, no conversion). Some the sim overwrites at its
   next frame. **The probe tries both per pair**: the event, then the variable set directly, each read back at once and
   a second later (does it hold?). Whichever holds is the value command's way; the table says which.
4. **The probe's shape**: `--measure <file>` on the add-on, the send probe's way (`send_check.rs`: pure script and
   reading, tested anywhere; the sim's part in `simconnect.rs`), reading once a sim frame, never through SideStick's
   17-a-second path. Per pair: the reading before; the low end, a quarter, the middle, three quarters, the high end,
   one past each end; each watched until it settles (up to a second); the reading before put back. A coded value
   (the radios' BCD, the transponder's) sends a known code and reads it in a readable unit (MHz, a squawk). The answer
   per pair: **works** (read back as sent, its range, its direction), **clamps** (where), **coded** (which coding), **held
   or overwritten** (the variable set directly), **ignored**. Written as a table of ours with the aircraft's title.
5. **The aircraft** (the sim's own first): **a default Cessna 172 first, then the
   A320neo**. The 172 is the plane the SDK's events are written for: "ignored" there means the event is broken; on the
   A320neo, which drives many systems its own way, "ignored" may mean the aircraft. Both runs side by side say which.
   Powered on the ground, parked, **engine off**, battery and avionics on (the autopilot's values need the avionics; with the engine running, the mixture's cut-off kills it and the throttle can move the plane).
6. **How long a run takes**: about 6 s a pair (7 sends, each up to a second to settle, then put back), so **about 5
   minutes for 50 pairs** per aircraft, twice with the variable set directly: about 10. Nothing to do but load the
   flight and watch.
7. **Safety**: everything put back after its pair; a pair that doesn't come back (a value that stays) is said in the
   report and the probe goes on; Ctrl-C puts back the one in progress. vJoy and HidHide untouched (SimConnect only).
8. **What it gives the stepper** (point 1 of the stepper's review): the range, the conversion between the event and its
   reading, whether a value read back is exact: what the add-on needs to apply a step itself.
**Agreed**: the plan as reviewed, **about 50 values, the Cessna 172 first**, then the A320neo.
**The stepper's review agreed**: the add-on applies the step
(`step <key> <amount>`), the core says how much; that's the split our "one stepper" meant, now said right (SideStick
the size, the value's owner the add). **The probe's review agreed**, engine off (above), with the put-back on a stop
and a miss, a start check (on the ground, engine off, parking brake), NaN and stale reads handled before the run.

**The second pass**.
**Where it differs from the first
pass, above, this one wins.** It's one add-on and
not the main app, so it needn't be perfect at launch: we do our best, the users tell us what's missing.

*Which values*:
1. **No table per aircraft** (as the catalogue's point 6: we don't check it per aircraft). A value has one setting of
   ours, the one measured on the 172. An aircraft that differs gets **its own game state** (or
   profile), whose buttons have their own values: the difference is there, not in the control itself. So **one
   event stays one control**, never twice in the catalogue (a "Duplicate" and the user's own labels weighed, not needed). Known and accepted: the A320neo's autopilot heading, altitude and speed
   ignore the sim's events, so they don't work there at first. Its own `L:` names may do it: read so far, **writing one
   works** (tested, the end of the review below).
2. **The first list**: the trims, flaps, spoilers, throttle, mixture, propeller, the autopilot's heading, altitude, speed
   and vertical speed, the baro, the lights on and off. **The brakes** (measured with the parking brake released: a curve, the end of the review below).
   **The radios and the transponder**: parked (below). **Measured**: the COM and NAV events' plain hertz twins (`COM_STBY_RADIO_SET_HZ`, `NAV1_STBY_SET_HZ`…) are exact on
   the 172; only the transponder (`XPNDR_SET`) and the ADF take coded numbers. On the A320neo COM and the transponder work, NAV1, NAV2 and ADF are ignored.
   **Six questions, answered** (`--radios`, MSFS 2020, 2026-12-23; NAV2's `…_HZ` twins and COM2's work alike):
   - **The odd channels**: 124.005, 118.655 and 121.510 taken exactly on both planes, in 8.33 and in 25 kHz alike. Only switching to 25 kHz
     moves one already there (121.510 became 121.500).
   - **The ends**: COM takes anything (110, 117.975, 137, 150 MHz): the range is ours to keep. NAV ignores what's outside (107.95, 118, 130)
     but 100 MHz put it at **0**: ours to keep too.
   - **The knob commands** move the standby one, on valid channels, the fraction with no carry even with `…_CARRY`. The 172 goes round at the
     ends (136.975 to 118.975, 117.95 to 108.95); the A320neo stops there for COM's whole MHz. A "Step" of ours adds little.
   - **The second radios and the swaps** (`COM_STBY_RADIO_SWAP`, `COM2_RADIO_SWAP`, `NAV2_RADIO_SWAP`) work on the 172, COM's on the A320neo.
     `NAV1_RADIO_SWAP` not proven on the 172 (both frequencies were 110.50 in that run).
   - **The A320neo's NAV isn't deaf**: number, knob and swap are taken, then the plane writes its own back at once. No use to us.
   - **The transponder**: 0021 fine, 1288 (a digit it can't have) became 1200, on both. Its state set directly (standby, on, altitude) holds on
     the 172; the A320neo puts its own back.
- **The cockpit's screens follow** the readings on both (checked by eye): COM1, COM2 and the code, NAV1 and NAV2 on the 172.
   **Planned, then parked**: "The radios and the transponder" below.
3. **Ours first, the user's own second**: the first version has the measured values only, the others stay grayed. The
   user's own values are the next step, still before v1.0 ("The user's own values" below).

*What a button does with a value* (the sketch:
[docs/gui/value-command-editor.html](gui/value-command-editor.html), validated):
4. **Only the choices that make sense, the most useful first and picked**: brakes "Hold at", "Set to" (no "Step"); spoilers "Hold at", "Set to",
   "Step"; the trims and the autopilot's and the baro's values "Step", "Set to"; flaps, mixture and propeller "Set to"
   only (the review below, points 2 and 3); throttle "Set to", "Hold at"; lights "Set to" On or Off. **No "Step" on throttle, mixture and propeller**
   (they are on an axis anyway, with the device's own ends).
5. **"Hold at" on release**: an axis driving the same value takes back, else the value goes to its rest (brakes off,
   spoilers in, throttle at idle), never "where it was" (with the parking brake set, that reads as full brakes).
6. **"Step" typed in the value's own unit** (0.2 %, 5°, 100 ft; replaces "a full sweep takes N clicks" for "Step", which
   stays encoder to axis's). One button up, another down; an encoder's click is one step. Held, it repeats like a
   keyboard's key: a short pause, then 10 a second, no setting. **Never 0: 0.1 % at the least**,
   1 for a value in whole numbers (a degree, a foot). It stops at the ends unless "Wrap around" is ticked, **a box
   shown only on a value that goes round** (the heading). One mark on the value in the add-on's list, nothing more.
7. **A two-position switch needs nothing new**: "Set to" On on the press, "Set to" Off on the release ("Sends"). A macro
   step or a cycle row can "Set to" or "Step".
8. **What an axis can do is left to the axis**. A value can have both (an aileron trim on a wheel and on two
   buttons). **The last one moved wins** (the review of the
   stepper, point 6); the axis takes back only on a real move, a jitter at rest never undoing a step; it then jumps to
   where the wheel is, and the button's editor says the axis drives it too.
9. **The value is the action's, never the catalogue's**: the
   catalogue knows only what a control takes (0 to 100 %). So a cycle has four rows of `FLAPS_SET`, each with its own
   value, and one entry serves a button and an axis.
10. **Flaps "Set to" in percent**: the notches differ per aircraft; one notch up and one down are commands already.

*A value's settings in the catalogue window*:
11. **Our measured values have nothing to set**: a click says what one takes ("0 to 100 %", "0 to 359°, goes round").
12 to 14. **The user's own values**: below ("The user's own values").

**The user's own values** (the sketch: [docs/gui/own-values.html](gui/own-values.html),
validated; points 12 to 14 above). A value we haven't measured, grayed today, set up by the user in the
catalogue window, under its row. A plane's own `L:` name too, typed, now sent as well as read.
1. **"What is it for?" first: a button or an axis** (it narrows what is asked and a wrong pick shows by itself).
   Nothing else shows until it's picked. Changed in the same place, the numbers typed are kept. Opened from a button's or an
   axis's menu, it's already picked.
2. **A button: nothing to set in the catalogue.** Its number is on each button's editor (point 9 above): "Set to" has one,
   "Hold at" has two, the number held and "Let go, then", 0 filled in. In a macro step and a cycle row: "Set to".
3. **An axis: the lowest, the highest and "At rest"**, sent at Off: filled in (0 when it's in the range, else the lowest), the
   user can change it.
4. **An axis value works on a button too, always**, no option for it. A button value is
   not offered on an axis: it has no ends.
5. **The numbers are the sim's own**, as tried, never 0 to 100 %: many of these are switches or positions.
6. **No "Step" and no "Read it from"**: the reading may count another way than what is sent. Added if someone asks.
7. **"Try it"**: a number, "Send", the user watches the plane. One send per click, nothing put back. On the add-on's stripes, apart
   from the settings; only while On with a flight loaded, else all of it is grayed but the line saying why.
8. **Not offered in the menus until it's ready**: its row says "to set up" or "an end missing" in orange. One of ours says
   what it takes, nothing to set.

*The proposal's details*: (a) a shared profile carries its values' settings, the other PC's own
win; (b) a control of the user's that we measure later stays the user's, else "8192" would be cut to our 100 %; (c) on an axis
value, a button's number and "Try it" are not held to the two ends: the user tries past them to find them; (d) "Let go, then" on
an axis value starts from its "At rest", and an axis driving it takes back first, as point 5 of the second pass; (e) a type
changed from axis to button while an axis of a profile uses it: an orange finding there, nothing removed; (f) "Try it" on a value
an axis drives: the last one moved wins (point 8). Performance: no work added per update, "Try it" is one send on a click,
the budget unchanged.

*The review* (against the code). **Good to build**; (a), (c), (d), (e) and (f) agreed, (b) with point 1:
1. **A number never changes its meaning from one PC to another.** Ours are in percent or degrees, the user's own in the sim's raw
   numbers. The day we measure `COWLFLAP1_SET`, "8192" in one profile and "50" in another would be the same control in two scales.
   So the **profile says which**: its copy of the user's value is there, its numbers are raw; no copy, they're ours. This PC's
   settings win for the ends and "At rest" only, never for the scale. To move to ours: remove the user's own from the catalogue and add
   the control again.
2. **A table of its own**, `[[addon.value]]` in `bindings.toml` and `[[value]]` in a profile (`name`, `for = "axis"`, `range`, `rest`),
   not the `[[typed]]` of names read and commands. There a name is one thing only: an `L:` name already read (a state on
   `L:INI_HEADING_DIAL`) could not be sent too, the very case wanted. Build 12 refuses a profile with one.
3. **The add-on's part is the big one**: its values are a fixed list today (`list.rs`), each with its place, its lane and who has it.
   The user's own need lanes made while it runs, mapped to an event or a variable set directly (an `L:`). The wire: `value typed-4
   <name>`, then `put`, `start` and `axis` as today. `addon.toml` format 11 says the add-on takes them; an older one keeps them grayed.
4. **"Let go, then" is told at the start**, with the hold (`start typed-4 1 0`), not at the stop: if SideStick crashes or its line is
   lost, the add-on already knows where to let go (K11).
5. **An event takes whole numbers only** (the SDK's), an `L:` name decimals too. 0.5 on an event is refused as it's typed, never
   rounded in silence.
6. **What "Try it" can't help with**: 389 of the values are the SDK's own list, not checked. Some take two numbers (a light's place, then
   on or off) while we send one. Some take a code. They do nothing, or not what one expects: that's what "Try it" shows. No list of
   them kept.
7. **"Try it" needs the add-on running**, so a profile with MSFS in it. On without one, the grayed line says that instead ("Switch on a
   profile with MSFS in it to try it"). It goes to the add-on off the engine's step, as "+ Add…"'s try does. Nothing is kept.
8. **"At rest", when it's sent**: at Off, but also at a profile switch and when the lever's device is gone (a mode change keeps the value
   since M20). So the words are "sent when you switch off, change profile or lose the lever".
9. **At most 64 per add-on**, as names read. A value that goes the wrong way for the lever: "Inverted" on the axis, the lowest stays
   under the highest.

Performance: (1) per update, nothing new; the add-on looks at 64 lanes more at most, per send, not per step. (2) No thread or wait. (3)
The budget unchanged. **The build**: the core with the two files, the add-on, the GUI: three PRs.

*As built, the core* (`crates/core/src/game/own.rs`): as above, with what the code asked for:
- **One more line on the wire.** `value typed-4 <name>` doesn't say where an axis value's two ends are, and the add-on needs them to
  turn -1 to 1 into the game's numbers, and to put the value at rest if SideStick dies. So an axis's gets
  `ends typed-4 <lowest> <highest> <at rest>` after it, said again when they change.
- **`[typed_values]` in `addon.toml`** (format 11) says the add-on takes them; its `variables = ["L:"]` says which names are set
  directly: decimals too, and never a plain command. Any other name is an event: whole numbers only.
- **An end typed alone is kept** in `bindings.toml` (`lowest` or `highest` in place of `range`), so closing the window loses nothing.
  A profile only carries a value that is ready.
- **"At rest" outside the two ends** isn't ready either, as an end missing isn't.
- **Once we measure one the user has** (point 1): the catalogue goes on showing the user's. A profile with its copy, or that doesn't
  use it yet, has raw numbers; one that uses it without a copy has ours. Decided once, as the profile is read: one scale per profile.
- **A parked device's stacks** keep the copy too, so what comes back is still raw.
- **No rename**: a name typed wrong is removed and added again.
- **The MSFS add-on**: a lane per value, made as SideStick names it, beside the measured ones: the same rules (the last one moved wins,
  a hold wins while it lasts), its numbers never scaled. An `L:` name is set directly as a plain number; its unit can't be said. Its
  version starts at 0.9, 1.0 being all of it.
- **The add-on died while a value was held**: where it lets go died with it, so SideStick says the hold again, then the stop.
- **Let go just as SideStick stops**: the value now still goes to its rest. It could be lost before, for our own values too.
- **The window**: a value just added opens on "What is it for?". Each field saves as it's left, one Ctrl+Z each; one that isn't a number
  stays orange and the last good one is kept. "Watch the plane" and "with a flight loaded" are the MSFS add-on's own words, in its
  `[typed_values]` (`watch`, `try_when`), as SideStick says nothing of MSFS by itself; neutral ones without them.
- **"Try it" in a paused flight** is grayed too, the pause menu included, and says so: nothing moves, so there's
  nothing to watch.
- **From an axis's menu, a name typed by hand is a value**, whatever its name says: a plain command drives no axis.
- **"Add to my catalogue"** on a shared profile's value takes its settings too.
- A later profile's numbers can't be read by build 12: a `then` in an action, a `[[value]]`, a `value` in a parked file.

**The radios and the transponder: parked**. Why: a frequency changes with every airport and controller, so it's tuned, which the sim's own commands do well on an
encoder ([the recipe](RECIPES.md#tune-a-radio-with-an-encoder)). A fixed one has few uses (121.500, 122.800) and works as the user's own
value, in Hz. Only the transponder's fixed codes (1200, 7000, 7700) need us, and they are most of the work. **Asked for: start from here.**
The design as agreed (the sketch: [docs/gui/radios.html](gui/radios.html), parked too; the measures: "Which
values", point 2, above):
1. **Five values**: COM1, COM2, NAV1 and NAV2, each its standby frequency, and the transponder's code. Left out: the ADF (coded
   numbers, ignored on the A320neo) and the transponder's modes (standby, on, altitude: the A320neo puts its own back).
2. **"Set to" fills the standby one, never the one in use**, as on a real radio. The swap is a command already in the catalogue. Both
   on one press (guard on 121.500): a macro, "Set to" then the swap.
3. **No "Step"**: the sim's own knob commands do it on an encoder, on valid channels ([the recipe](RECIPES.md#tune-a-radio-with-an-encoder)).
4. **Buttons only**, a macro's step and a cycle's row included, never offered on an axis.
5. **Typed as on the chart**: COM 118.000 to 136.990 MHz, NAV 108.00 to 117.95 MHz, always written with all their decimals. The code
   has **four digits from 0 to 7**, its zeros kept (0021). An 8, a 9 or a fifth digit isn't taken as it's typed.
6. **A number that doesn't do** (outside the range, a code of three digits) is orange with what it takes, the last good one kept: never
   moved to the nearest end, which would be another station. Found on the sketch: 1288 lost its 8s and became 0012, so a short code is
   never filled up with zeros.

**Known limit**: NAV does nothing on the A320neo, the plane writes its own back at once. The guide's MSFS page says so when it's built.

*The details proposed*:
- **The events**: `COM_STBY_RADIO_SET_HZ`, `COM2_STBY_RADIO_SET_HZ`, `NAV1_STBY_SET_HZ`, `NAV2_STBY_SET_HZ` and `XPNDR_SET`. The coded twins
  (`COM_STBY_RADIO_SET`…) stay the user's to add, as every name.
- **The frequencies fit `Way::Event`** as it is: 118 to 136.99 MHz on 118,000,000 to 136,990,000 Hz, a line, rounded to the Hz.
- **The code needs a way of its own** in `list.rs`: its four digits sent as BCD (0021 is 0x0021). The profile and the wire carry the
  number as read (21), the add-on codes it.
- **Three things `addon.toml` can't say yet**: buttons only, how many decimals are always shown, a code of N digits from 0 to 7.
  SideStick knows nothing of radios by itself. So a new format, which older builds refuse.
- **A radio the user already set up as their own value** stays theirs, in Hz ("The user's own values", the review's point 1 and "Once we
  measure one"). These names make that case likely, so **`own_key` taking our key for the user's name by case is fixed first**.
- **To try on the sim**: a number inside the range that isn't a channel (118.007, 110.32), never measured; `NAV1_RADIO_SWAP`, not proven.

Performance: (1) per update, nothing new. (2) No thread or wait. (3) The budget unchanged. **The size: short**, one PR.

**Adding and updating an add-on, in v1.0 too** (the sketch:
[docs/gui/addon-install.html](gui/addon-install.html), validated).
1. **Each add-on in its own zip**, never all in SideStick's: nobody gets an add-on they don't need, and one that breaks
   something breaks it only for those who have it, so their reports point at it. Weighed: SideStick running the add-ons beside
   its own exe, nothing to install, turned down for that reason. **What is an add-on**: a game's, and the in-game overlay
   (DESIGN.md "The overlay's shape"); a device never is, it lives in SideStick.
2. **"Add or update an add-on…"**, in Settings › Add-ons (also planned in "+ Add device", which the app doesn't have): the user picks the zip they downloaded, SideStick
   checks it and puts it in the add-ons folder (`%APPDATA%\SideStick\addons`, as today).
3. **All checked before anything is touched**: one of ours, and it fits this SideStick. If not, the dialog says why, that nothing was
   changed, and links to the right one.
4. **One dialog, one click**: Add, Update ("You have 1.0"), "Replace it" for the same version (an antivirus took its exe), "Go back
   to 1.0" for an older one: asked, not refused, the way back from a bad update. For these last two "Cancel" is the suggested button.
5. **The old one goes to the Recycle Bin.** The user's own controls, names and catalogue stay (`bindings.toml`).
6. **Grayed while On**, saying why: the add-on may be running.
7. **An add-on gets a version of its own**, shown in Settings › Add-ons and in reports, not on its card (the game's is there). One without (build 12 and before) counts as older than any.
8. **Later, with the update check** (DESIGN.md "Updates"; the add-ons' part designed since: "The add-ons list in Settings" below): SideStick first, then the add-ons the user has, by the same steps, the
   download made by SideStick. Only if the user ticked the check, and each one on a click. When SideStick's own check at launch is built, we
   see how the add-ons' check joins it, the new ones (point 12 there) with it.

*Questions for the review*: (a) the version's place in `addon.toml` and what says "needs SideStick 0.6" (the format and the
wire's version know that it doesn't fit, not which SideStick would); (b) the zip unpacked beside the folder first and swapped in
once whole, so a failed copy leaves the old one in place; (c) a zip's entries kept inside its own folder (no `..`, no absolute
path), its size capped; (d) two folders of the same add-on (the doctor's orange row): which one is replaced; (e) `release.ps1` makes
a zip per add-on; the guide and the change log say it once for testers. Our signature is only a name in a file, so this check
stops a mistake, not a forged zip: the same trust as copying the folder by hand today. Nothing on the hot path.

*The review* (against the code). **Good to build**, with four holes closed:
1. **(a) A header any SideStick can read, today's and tomorrow's**: `addon.toml` is read strictly, so an older SideStick finds only "format
   11 isn't one it reads" in a newer add-on's, never its name or what it needs. Its first lines (`signature`, `short`, `version`,
   `needs_sidestick`; `[needs]` is SimConnect's already) are read alone first, everything else ignored. They **never change their meaning**. That's how the dialog can say "MSFS 2.0
   needs a newer SideStick".
2. **What it needs is said in words, not compared**: every tester build is 0.4.0 (`v0.4.0-t12`), so "needs 0.6, you have 0.4" can't tell
   two of them apart. Whether it fits is the **format's** answer; `needs_sidestick = "tester build 13"` is only what the dialog shows, beside
   what Settings says of this SideStick.
3. **"Too old for this SideStick" can't be seen in the file today**: the wire's version is only said once the add-on runs. Every
   format since 1 is still read. An oldest format SideStick takes, raised when the wire changes, answers it before anything is touched.
4. **An add-on of ours this SideStick has never heard of** (the overlay, on an older one) isn't "not an add-on": a good header with an
   unknown signature says "{name} needs a newer SideStick".
5. **(b) The swap**: unzipped beside the add-ons folder, not in it (Settings' "Refresh" and the doctor would see it twice for a moment);
   the old folder moved aside, the new one in its place, then the old one to the Recycle Bin. A move that fails puts the old one
   back. A folder held for a moment (an antivirus, an Explorer window) is tried again for 200 ms, as a rename is, then said.
6. **(c) The zip**: our own `zip` crate (the backup's), names from it only through its safe path, 100 MB unpacked and 100 files at most, and
   the exe its `addon.toml` names must be in it. SideStick's own zip picked by mistake: "This is SideStick itself, not an add-on."
7. **(d) Two folders of the same add-on** (built): neither runs today. **Agreed**: both go to the Recycle Bin, the new one takes their
   place, the dialog says it ("You have it twice: both go to the Recycle Bin"). A folder that doesn't read is replaced the same way.
8. **(e) The release**: each add-on has a repo of its own, which makes its zip, `sidestick-msfs-<its version>.zip`, with its own number and its own
   change log, in a GitHub release of its own (tag `v<its version>`).
9. **Going back to an older add-on** can leave a profile sending what it doesn't list: orange as today ("not in its list"), nothing to add.
10. The add-on's version goes in the session log's "found" line and the report too.

Performance: nothing on the hot path, all of it Off. **The build**: one PR, the core's header and the GUI together, then the release script.

*As built*: the rules in `sidestick_core::game::install` (what the zip is, versions compared, what happens), the
files in the app's `addon_zip.rs`, the words in `addon_ask_words.rs`. What the design didn't say:
- **A damaged zip of ours** (its list doesn't read, its exe missing, a download cut short) has its own words: "This add-on's zip is
  damaged. Download it again."; the rest of "not ours" is one refusal.
- **What's put in place is what was checked**: the zip is read whole into memory before the dialog, not read again at the click.
- **A folder named as the add-on that says nothing that reads** counts as it and is replaced. Another add-on's never is.
- **A Recycle Bin that refuses**: the new one is in place, the old one stays in `addons-old` beside the add-ons folder, said in the
  session log. Never deleted.
- **Restored from the Recycle Bin**, the old one goes back to `addons-old`, not to the add-ons folder: the way back is "Go back to",
  with its zip.
- **An add-on's zip may have one folder around its files** (made by hand); ours has none.

*The order*: **the user's own values first**. Testers replace the MSFS
add-on's folder by hand once more for it. The header of point 1 (`version`, `needs_sidestick`) goes in with format 11, so it's there when
this dialog comes.

**The add-ons list in Settings, one click and no zip to find** (the sketch:
[docs/gui/addon-list.html](gui/addon-list.html), validated; replaces the buttons of point 2 above and starts point 8).
The app is open there already, so it does the download, a first step toward the automatic update check.
1. **Settings › Add-ons lists every add-on this SideStick can run**, installed or not, from what it knows itself: the list opens without
   internet. Not installed: **Add**. Installed: its version and **Remove**, with **Update** beside it when a check found a newer one. In
   place but broken (its exe gone, a folder that doesn't read, there twice): an orange line and **Add again**.
2. **It goes online on a click only**: Add, Update, "Check for updates". The check when SideStick starts, a box to tick, comes with SideStick's own update (DESIGN.md
   "Updates").
3. **No question on Add and Update**: the click said it. The mouse over Update says that the old one goes to the Recycle Bin and that the
   user's own controls and names stay. A bar under the line while it downloads, with Cancel; a toast once it's in place.
4. **Remove asks**: to the Recycle Bin, the user's own controls and names stay, how many profiles use it (that part of them waits until
   it's added again). Cancel is the suggested button.
5. **No network connected** (the cable out, the Wi-Fi off): what needs it is grayed and says so. Windows is asked, nothing is sent to
   find out. Its "no internet" alone grays nothing, it can be wrong: the click tries. A click that
   fails: an orange line, nothing changed.
6. **Refused, in orange under the line, nothing changed**: a download that isn't the one we published; a version that needs a newer
   SideStick ("Get SideStick…" in place of Update: it opens SideStick's own update, DESIGN.md "Settings", Updates).
7. **While On**, all grayed but "Check for updates".
8. **"Add from a zip…"** stays as a small link, with the dialog of "Adding and updating an add-on": a PC without internet, going back to an
   older one. "Add-ons folder" beside it. "Get add-ons…" and "Refresh" go: the folder is read again each time Settings opens.
9. **The zips are public, on each add-on's own repo**, as its releases: our site's add-ons page shows what exists, SideStick downloads from those releases and nowhere else.
**This rule is for going public**: before that, the practice zips come from a small server of ours (real https), no login and
   no code to throw away. Only a test build knows its address.
10. **A download is signed**, checked before anything is downloaded (a key in the file's name could be copied by
    anyone). We publish a small signed list: each add-on, its version, the SideStick it needs, its zip's size and fingerprint. SideStick
    carries the public key, checks the list before downloading and the zip against it before unpacking.
11. **The version opens the add-on's change log**, as SideStick's own version in the title bar opens What's new: no
    button of its own. Underlined under the mouse, the tip "What's new". The installed version opens the log that came with it, so without
    internet too. "1.1 is out" opens only what's new since the user's version, to read before updating. After an update, its toast has a
    "What's new" link; nothing opens by itself. A card over Settings, laid out as What's new. While On too: reading changes nothing.
12. **An add-on this SideStick doesn't know yet shows too** (**to build before
    launch**, as a SideStick already out would never learn it). Last in the list: its name with "new" in sky blue, one line on what it does, "Needs a
    newer SideStick." and **"Get SideStick…"**. No orange: it's news, nothing is wrong. After "Check for updates" only, as nothing is asked by
    itself. In the user's language, in English when that line isn't translated. Only once it's really out, never "coming soon". It's
    text: nothing in it can be downloaded or started. "All up to date" can stay above it: that's about what the user has. The button works
    while On too: it only opens SideStick's own update, or our page. Once SideStick is updated, its normal row with Add takes over.

*Weighed, not kept*: a "Download" on the web page that opens SideStick. It needs an entry in Windows' registry (our guide says we write
none), the browser asks too and any site could open it.

*The details proposed*:
- **The change logs**: each add-on's `CHANGELOG.md` in its zip, read from its folder by the What's new tab's own reader (`changelog.rs`). A
  new version's text comes with the signed list, so "Check for updates" has it and the click asks for nothing more. Its size capped. An
  add-on's folder without the file (one from before 0.9): its version is plain text.
- **The secret key** is never in a repo, a log or CI.
  Lost or stolen, only a new SideStick changes it. Room for a second public key from the start, so a new key can come before the old goes.
- **An old list served again** can't take anyone back: Update only shows for a version newer than the one in place.
- **The signature**: Ed25519 over the list's exact bytes, SHA-256 for the zip, both from known crates (`cargo deny` passes). The list's
  addresses can't lead out of our repos' releases. The size is said before and capped, the zip read whole into memory, then today's checks.
- **The zips as releases of each add-on's own repo**, not files in it: every version would stay in its history for good. To check: whether a tester
  sees any difference (none expected).
- **The download on a thread of its own**, never the window's; Cancel, closing Settings or a Switch on stops it with nothing changed.
- **`tools/addons-list.ps1`** makes the list and signs it; publishing stays a step of its own.
- **A new add-on's entry** (point 12): a kind of its own in the signed list, `[[new]]`, with its `signature`, its
  `name` and a line per language (`what.en`, `what.fr`); no zip, size or address. Shown only when this SideStick doesn't know the signature.
  A wrong one is left out, never refusing the list. Plain text, the name cut at 40 characters, the line at 120, all counted in the 64 KB. The page
  "Get SideStick…" opens is in SideStick, never in the list. The signing tool takes these entries from a small file of ours in the repo; one goes in once the
  SideStick that runs it is published.
- **The docs**: the welcome says "What leaves your PC: nothing by itself. Each check and download is yours to decide.";
  "sends nothing over the internet" in the guide (before you start, sending a report) and DESIGN.md say what a click does: our
  web host sees the PC's address, nothing else is sent.
- **Before the first public zip**: the licence (GPL-3.0) goes with it and so must a way to its source.

Performance: nothing on the hot path, no download while On; "Check for updates" while On is one small request off the engine's thread.

**The review of the add-ons list** (read against the code, the sketch and three small probes on Windows, 2026-12-24:
the crates in a throwaway project under our `deny.toml`, Windows' own "online?" answer, how GitHub and our site serve a file; nothing
built). The design holds: the list, its buttons and "Add from a zip…" sit on what the dialog for the zips built.

*Five points, each with its decision:*
1. **Until launch a tester's list would have dead buttons**: Add, Update and "Check for updates" have nowhere to go (point 9 gives the
   testers no door). Proposed: a tester build before launch shows the rows with the version, its change log, Remove and "Add from a
   zip…"; the three online buttons come with the public repo, as SideStick's own check. **Decided**: as proposed.
2. **An add-on in place but broken has no button**: its exe taken by an antivirus, a folder that doesn't read, the same one twice. "Replace
   it" does it today from the zip; in the list Update only shows for a newer version, so it would take Remove then Add. Proposed: the row
   says it in orange ("Its program is missing") with **Add again** in place of Update. **Decided**: as proposed.
3. **"No internet" can be wrong.** Windows' answer comes from a small test of its own (it asks a Microsoft address): behind some VPNs or ad
   blockers it says "no internet" while everything works, so the buttons would be grayed for nothing with no way past. Proposed: grayed only
   when no network is connected at all (the cable out, the Wi-Fi off). In doubt the buttons work and a click that fails says it in orange. **Decided**: as proposed.
4. **What we tell the user about the network.** The welcome's "What leaves your PC: nothing. SideStick sends nothing over the internet." and
   two guide pages stop being true. **Decided**: "What leaves your PC: nothing by itself. Each check and download is yours to
   decide." It holds for the check at launch too, a box to tick. The guide adds that GitHub sees the PC's address, as any website does.
5. **The release script signs by itself**: someone who takes over our GitHub account can't push a false add-on
   through the list. SideStick's own zip stays unsigned.

*Agreed as designed:* the key never in a repo, a log or CI; room for a second public key; an old list can't take anyone
back (`install::compare` does it already); SHA-256 on the zip; the zip whole in memory, then today's checks; change logs read by
`changelog.rs`; the download on its own thread; publishing a step of its own.

*Thirteen doubts, each with a proposal:*
1. **The list and its signature in one file.** Our site is GitHub Pages: each file may be kept 10 minutes on the way (`max-age=600`, measured).
   In two files, a new list could come with the old signature and a good download would be refused as not ours. One file: the signature's
   lines, an empty line, then the list, whose exact bytes are what's signed.
2. **"Our site and nowhere else" can't hold with the zips as releases** (point 9 against the zips' line above). A release's address is on
   `github.com`, which sends on to `release-assets.githubusercontent.com` with an address made for the moment (measured). Proposed: the list on our
   site at one fixed address built into SideStick; the zip's address starts with our repo's `releases/download/`, checked; the redirect
   followed, https only. Where the bytes come from then matters little: the signed fingerprint decides.
3. **The signature: minisign's format, not one of our own.** `minisign-verify` (MIT, no dependency, passes `cargo deny`) checks it; each key has
   a number, so two public keys are easy to tell apart; the `minisign` crate signs, in a small tool of ours (point 4). `sha2` for the zip passes too.
4. **A second key pair from the start**, its public half in SideStick: the first one lost or stolen, the second
   signs the next list while a new SideStick drops the first.
5. **The download through Windows' own WinHTTP**, by `windows-sys`, which we have. It uses the PC's proxy settings and Windows' certificates, kept up to date
   by Windows. The usual crate, `ureq`, brings about 20 crates, a few we have; both ways of setting it up fail our licence check (Mozilla's certificate
   list under CDLA-Permissive-2.0, to be weighed if we wanted it) and its default builds a C library. The cost: some `unsafe` code, kept in one file.
6. **No token: practice from a PC of ours instead.** GitHub serves a private repo's file another way (its API, a login, another redirect), so we'd
   write, test and throw away code that isn't the one launch uses, with a secret in it. Proposed: in a dev build an environment variable gives
   the list's address, a small web server on that PC with the real zips and a test key that only dev builds know. Every case
   is tried there, "not ours", a slow download and Cancel included. The GitHub redirect: one test run by hand on any public release.
7. **Several versions per add-on in the list**, each with the `format` its `addon.toml` has. `needs_sidestick` is only words ("tester build
   13"), the format is what decides. SideStick takes the newest one it can run, so an older SideStick still has a working Add instead of only
   "needs a newer SideStick".
8. **The list has a format too**, in its address (`addons-1`): unknown fields and add-ons are ignored, a new shape gets a new address and
   the old one stays up for older builds.
9. **An antivirus may dislike it**: an unsigned program that downloads an exe and starts it is what a bad one does. Defender to be tried
   with the release exe before it ships; "Add from a zip…" stays the way around.
10. **Remove goes straight to the Recycle Bin**, from the add-ons folder: restored from there, it's back in place. Through the update's swap it
    would come back in `addons-old`.
11. **What's new since yours needs the version in each heading**: "## MSFS add-on 0.9 (2026-12-24)", the last word before the date.
    `release.ps1` already refuses a log without it. The list's texts capped at 64 KB in all, the zip at 20 MB (0.3 today).
12. **The bar only after 0.3 s**: today's zip is there before the eye sees it, a flash looks like a fault.
13. **The source of the first public zip** (GPL): at launch the code repo itself is public, the add-on's source in it. Nothing
    more to settle if the repo opens before the zip does.

*The three questions*: (1) nothing on each update. (2) One thread, only from a click to its end; Switch on stops a download and is never
kept waiting by it. "Check for updates" while On is one small request, nothing the engine waits for. (3) The budget unchanged.

*The size*: two PRs. The core first (the list read, the signature, which version fits, tests on any machine), then the window with the
download, the guide and the release script.

**The answers to the thirteen** (the site's 10 minutes, GitHub's redirect and the two crates' licences checked twice). **All
agreed, green to build**, the core first. Where nothing is added, "agreed" is all:
1. **Agreed.** Two things with it. The list's file must keep its exact bytes: `-text` for it in the site repo's `.gitattributes`, or a checkout
   on Windows may change its line endings and break the signature. And **the zip's release goes out first, the list after**, or a click in
   between finds nothing. Once published, `tools/addons-list.ps1 -Check` downloads both and checks them as SideStick would.
2. **Agreed, each add-on's own repo**: the list on our site, the zips from the releases of the add-on's repo, GitHub's redirect to its download address
   followed, that one only and https only. **Built**: the place the zips may come from is checked,
   one per add-on. The download stops at the signed size.
3. **Agreed**, the older signature kind refused (`allow_legacy` false). **What the list is and its format are inside the signed text too**
   (`what = "addons"`, `format = 1`), checked: the same key will sign SideStick's own updates one day, and one signed file must never pass
   for another.
4. **Agreed.** A stolen key still signs for a SideStick not updated since: accepted, said here.
5. **Agreed.** Short timeouts and the cancel looked at between two reads, so closing the app never waits for the network. Its name to the server is
   "SideStick" alone, no version: nothing else is sent, as the guide says.
6. **Agreed, no token**: code written to be thrown away, with a secret in it, tests the wrong thing. The practice server is point 9's. Plain `http` for `127.0.0.1` alone. The address variable, the test key and that exception are in test
   builds only, and `release.ps1` refuses an exe that holds the test key, as it does for a personal path. **At launch, once the repo is
   open and before it's announced**: Add, Update and a refused file tried with the real release exe, on the real address.
7. **Agreed, one entry per format, the newest of each**: the list stays short. A format older than `OLDEST_FORMAT` is skipped too. The row, when a newer
   one doesn't fit: Add or Update gives the newest that does, and "1.1 needs a newer SideStick" stays under it with "Get SideStick…".
8. **Agreed** (the format inside too, point 3).
9. **Agreed.**
10. **Agreed.** Restored after a new Add, it's there twice: point 2 of the five has its row.
11. **Agreed.** The tool puts in the last few versions' sections, not the whole file: SideStick's own is 49 KB already. The user's version not among
    them: all of them shown.
12. **Agreed**, the button grayed at once, "Cancel" with the bar.
13. **Agreed**: the order goes on the launch list, the repo open before the first public zip, its tag the zip's source.

**A gap between points 1 and 2 of the five**: "Add again" is a download, so a tester build before launch can't have it. There, the orange line stays
and the button is **"Add from a zip…"** on that row: the same dialog as today, "Replace it".

**As built, the core** (the first of the two PRs: nothing the user sees yet, no download, no key made):
- **The list**, `crates/core/src/game/addon_list.rs`: the file's shape is at its top. `List::open` believes nothing before the
  signature: too big (128 KB), not signed, the older kind of signature, a key that isn't ours, a changed byte. Then, inside the signed text: another
  kind of file, a newer shape, a zip from elsewhere, an entry that is wrong. Each has its own reason, for the log and the tests: the window
  says "What came back isn't what we published" for all but the newer shape.
- **One wrong entry refuses the whole list**, rather than leaving a row out in silence. The signing tool reads its own list with this same code
  before it's published, so a mistake of ours stops there. A field or an add-on this SideStick doesn't know is ignored.
- **Where the zips may come from** is `Source::zips`, beside the list's address and the two public keys: `https` only, the rest of the address plain names
  (no `..`, no `?`). Each add-on has a place of its own, worked out from its signature: the releases of the repo `sidestick-<signature>`
  (`addon_list::ZIPS`). So a repo keeps its name for good. An entry that leads to SideStick's repo or to another add-on's is refused. In test builds: `http` on `127.0.0.1`.
- **The rows**, `crates/core/src/game/addon_rows.rs`: for each add-on its state, what a click gets and the newer one that needs a newer
  SideStick. Two cases the design didn't name:
  - **"In place"**, no list read yet: the version with nothing said of an update. "Up to date" only shows after a check.
  - **"Made for a newer SideStick"**, a fourth way to be broken: SideStick put back to an older build beside a recent add-on. "Add again" then takes
    the older add-on that fits. Its words are to write with the window.
- **"Add again" never goes back either**: broken in place at 1.1 with a list that only has 1.0, the row has no download ("Add from a zip…" stays).
- **What's new since the user's version** is cut from the change log by its headings, given back as text for `changelog.rs`. A heading without a
  version and its date ("## Known bugs", "## Checked on MSFS 2024") stays with the version above it.
- **A newer add-on's entry refuses nothing**: of one made for a newer SideStick only the version and the change log are
  read. **The rule**: whatever loosens a check for the entries that fit (the zips' place, the most a zip weighs) takes a new list address,
  `addons-1` staying as it was for the SideSticks out there.
- **A zip in memory** goes through the same reading and checks as one picked by hand (`addon_zip.rs`, `read_from`).
- *The three questions*: (1) nothing on each update. (2) No thread and no wait: this PR starts nothing. (3) The budget unchanged.

**As built, the window**:
- **The list** is the sketch's (`addon_list_words.rs` says what a row shows, `addon_list_ui.rs` draws it). "Get SideStick…" sits beside the orange line that
  asks for it, so an Update that fits keeps its own button.
- **Where the list is**: `addon_list::PUBLISHED`, the address on our site, the zips' place and the two public keys, in one value.
- **The download** (`fetch.rs`, WinHTTP): one redirect followed, GitHub's own to its download servers (the zips come from the add-ons' releases), any other refused; no cookie, no login. A download cut on the way says "didn't
  work", never "not ours". The zip's own name, version and format must be the list's, or it isn't put in place.
- **What was said goes once an add-on changed**: put in place or removed, by a click or a zip picked by hand. A Remove that
  fails says what's in the Recycle Bin and what stays.
- **One at a time**, on a thread that ends with it (`addon_store.rs`). Cancel, closing Settings or Switch on throws its answer away at once.
- **The signing tool**, `crates/sign`, never shipped: `key`, `spare`, `list`, `check`. It refuses to put a key in a repo or in SideStick's folder and reads
  its own list back with SideStick's code before writing it.
- **`tools/addons-list.ps1`** makes the signed list from the zip that was tried on the PC, never from a copy on GitHub: a zip swapped there by someone who took our
  account never gets our signature. It works before the zip's release, so the list is reviewed with it. A zip already published is compared first. It keeps the published list's other entries (it
  stops when that one can't be read; `-FirstList` for the very first). `release.ps1` is SideStick's alone and refuses an exe with the practice key in it.
- **Practice**: a build with `--features practice` reads the server `SIDESTICK_ADDONS` names (COMMANDS.md).
- **A new add-on** (point 12; the design reviewed, it holds): `[[new]]` as designed, read by `Fresh` in `addon_list.rs`. Three things added: ten at the most; when
  the 64 KB are full a new one is left out, the change logs first; ours sit in `addons/new.toml`, which the signing tool refuses if one wouldn't show whole on a
  SideStick that knows every other add-on (its own zip may be in the list too: that's how it comes out). It shows
  once the list was read: by "Check for updates", also by an Add or an Update, which read the same list.
- *The three questions*: (1) nothing on each update. (2) One thread, from a click to its end; nobody waits for it. While Settings is open Windows is asked every 2 s
  whether a network is connected, on the window's controller, never the engine. (3) The budget unchanged.
- **The keys are made** (`addon_list::KEYS`, for SideStick's own update too).

**For the review**: the first version is points 1 to 11, on top of the catalogue's core and
window. To settle there: the file's shape (an action's choice and its number, a value's unit, rest and "goes round" in
`addon.toml`), the wire's verbs (`step <key> <amount>`, a "set"), what counts as a real move of an axis (point 8), a
"Hold at" let go as the app stops (K11), the three performance questions. **To test in the sim first**: the brakes with
the parking brake released; writing an `L:` name (the A320neo's autopilot).

**The review of the second pass** (read against the code, the sketch,
`style.html` and the probe's own log, which has every number). The design holds and nothing in it
is hard to build.

*Five points, each with its decision:*
1. **At Off, what an axis drives goes to its rest** ([K11](EDGE_CASES.md#output-risks)), the middle when none is said. Right for a
   stick, wrong for the new ones: a trim or the flaps would move by themselves and a mixture lever at its low end stops the engine.
   The same when a mode or a profile no longer drives them. Proposed: only the throttle, the brakes and the spoilers go to rest. **Decided**: **all is released, as
   for vJoy**. So every value an axis drives has a rest: the middle for one around 0 (the trims, the vertical speed), the low end for
   the others (flaps up, mixture and propeller at 0 %), the throttle at idle. Known and accepted: Off with a mixture lever in use stops
   the engine. A button's "Set to" stays, as nothing holds it.
2. **"Step" on the flaps can do nothing.** They have notches (three on the 172, four on the A320neo): a step smaller than about
   half a notch falls back to the notch it came from, at each press (10 % on the 172 never moves them). **Decided**: **no
   "Step" on flaps, "Set to" only** (replaces point 4 of the pass): one notch up and one down are commands already (point 10).
3. **"Hold at" on mixture and propeller has no rest said** (point 5 names the brakes, the spoilers and the throttle). A mixture let go
   to 0 % stops the engine. **Decided**: **"Set to" only** for these two (replaces point 4 of the pass).
4. **The throttles**: MSFS has "Throttle" and "Throttle 1" to "4" apart. Seen in the sim:
   the first moves the power, not the levers bound to 1 to 4 (measured, the tests below: true of the `AXIS_…` ones we send, not of the ones MSFS sends itself). The CJ4's lever was heard as
   `THROTTLE1_SET` too. What it means: **five controls, not one** (one event, one control): the general one for a single lever, 1 to 4 for a
   lever per engine; nothing to read back, since a throttle has no "Step". One trap: "full throttle" held on the general
   one while two levers drive 1 and 2. Let go, "no axis drives it" would put both engines at idle. So **the general one knows it covers
   1 to 4**: let go, each engine goes back to its own lever, idle only for one with none. **Decided**: **all five in the first version**.
5. **The baro's unit**: hPa or inches. The sim takes hPa × 16 and one control has one unit (point 11, nothing to set). **Decided**: **hPa**.

*Clashes between the design and the numbers:*
6. **Several events move the same thing** (`FLAPS_SET` and `AXIS_FLAPS_SET`, `THROTTLE_SET` and `AXIS_THROTTLE_SET`…). The sketch's
   button is on `THROTTLE_SET`, our axis on `AXIS_THROTTLE_SET`: two controls, so "the axis takes back" (points 5 and 8) would never
   find its axis. **The first list has one event per thing**, for buttons and axes both. Its twin was grayed, "the same as FLAPS_SET"; since then it can be
   added like any other ("Every control we know…", below). Which one is in the first list, by the runs:

   | Thing | Event | Why this one |
   |---|---|---|
   | Elevator trim | `ELEVATOR_TRIM_SET` | the same way and scale on the 172 and the A320neo; `AXIS_ELEV_TRIM_SET` is reversed on one of them |
   | Aileron, rudder trim | `AILERON_TRIM_SET_EX1`, `RUDDER_TRIM_SET_EX1` | fine steps, the elevator trim's scale; measured on the 172 (point 7); on the A320neo the aileron one the same, the rudder's ignored as all its rudder trims |
   | Flaps, spoilers | `FLAPS_SET`, `SPOILERS_SET` | work wherever their `AXIS_…` do |
   | Mixture, propeller | `MIXTURE_SET`, `PROP_PITCH_SET` | work on the A320neo too, where their `AXIS_…` are ignored |
   | Throttle | `THROTTLE_AXIS_SET_EX1`, `THROTTLE1_AXIS_SET_EX1` to `4` | what MSFS itself sends for a bound axis; moves the A320neo's own levers, where today's `AXIS_THROTTLE_SET` moves its engines only (the tests below); exact on the 172 |
   | Brakes | `AXIS_LEFT_BRAKE_SET`, `AXIS_RIGHT_BRAKE_SET` | today's "Brakes" uses them; measured, a curve (the tests below) |
   | Autopilot | `HEADING_BUG_SET`, `AP_ALT_VAR_SET_ENGLISH`, `AP_SPD_VAR_SET`, `AP_VS_VAR_SET_ENGLISH` | point 7 for the altitude |
   | Baro | `KOHLSMAN_SET` | |
   | Lights | `LANDING_`, `TAXI_`, `NAV_` and `BEACON_LIGHTS_SET` | measured on both; `STROBES_SET` on the 172, works; `PANEL_LIGHTS_SET` ignored on the 172 |

7. **Three events don't do what the sketch asks of them.** The way out is the add-on's alone, unseen by the user: it may **set the
   reading directly** instead of sending the event (the probe's second way, its call to carry over).
   - `AP_ALT_VAR_SET_ENGLISH` isn't a set: 1,000 ft closer per send. The reading set directly holds on the 172.
   - `AILERON_TRIM_SET` and `RUDDER_TRIM_SET` take whole percents, so a step of 0.2 % (point 6 of the pass) can't be sent. Set directly
     they hold on the 172 (0.2 % too), the aileron one on the A320neo. **Measured on the 172**: their twins `…_SET_EX1` are lines over the elevator trim's range
     (steps of 0.006 %), so a plain event does it: those two are the first list's, the whole-percent ones their grayed twins.
   - `AP_VS_VAR_SET_ENGLISH` rounds to 100 ft/min: its least step is 100, not 1.
8. **"Spoilers" can't be "the one measured on the 172"** (point 1 of the pass), which has none: ours comes from the A320neo.
9. **0 % on a throttle is idle**, where it could have been the reverse (on Airbus levers): measured on the 172 and the A320neo (the tests below). So "goes to idle" and Off
   stay the axis' low end, nothing to change. On the A320neo the lowest quarter or so of the lever's range is the reverse's place: it stays at idle there, 50 % is the climb detent (as a
   lever bound in MSFS itself).
10. **"Brakes" becomes two controls**, left and right: a "full brakes" button is two "Hold at" actions, a recipe. The old
    `command = "brakes"` in a profile keeps working for good: the add-on holds both at 100 %, by the same code.
11. **The sketch draws a button's editor only.** A macro step and a cycle row take "Set to" and "Step" (point 7 of the pass) with their
    number, in editors with less room. Proposal: the same row there, after a small sketch. No clash with the style guide.

*The file* (`addon.toml` format 10; an older SideStick refuses it, as before):
12. **A table of its own**, `[[value_command]]` (`[[value]]` is taken, by readings; `[[axis]]` can't hold a light):
    ```toml
    [[value_command]]
    key = "heading_bug_set"          # on the wire, as today's
    event = "HEADING_BUG_SET"        # what the user sees and the profile says
    category = "Autopilot"
    unit = "°"
    range = [0, 359]
    least = 1                        # the smallest step (0.1 % for a trim, 100 for the vertical speed)
    round = true                     # shows "Wrap around"
    does = [{ step = 5 }, { set = 0 }]   # the choices, the first picked, each with its first number
    ```
    `rest`: where "Hold at" lets go and where an axis goes at Off (1); left out: 0 when the range holds a negative side, else its low end.
    `covers = ["throttle1", …]` on the general throttle. `switch = true` for a light (On, Off, never an axis'). `does` left out: an axis
    only (ailerons, elevator, rudder). The four `[[axis]]` move there with their keys. **How it's sent and read** (the event's
    numbers, the reading, set directly or not) stays in the add-on's `list.rs`: SideStick has no use for it.
13. **The profile**: the choice is the word, beside the command, in an action, a macro step and a cycle row alike:
    ```toml
    to = { game = "msfs", name = "FLAPS_SET", set = 33 }
    to = { game = "msfs", name = "AXIS_LEFT_BRAKE_SET", hold = 60 }
    to = { game = "msfs", name = "HEADING_BUG_SET", step = -5, wrap = true }   # down
    ```
    Numbers in the value's unit, a light's 1 or 0. `send = "on-release"` as today, on a `set` only. An axis names its event (`game_axis = "FLAPS_SET"`), an
    old key (`"throttle"`) still read. Build 11 or before refuses such a profile rather than losing the number.
    A number outside the range (another add-on version): clamped, never refused.
14. **In Rust**: the number kept as whole thousandths, not a float: a command stays comparable and sortable (the held set, the macros'
    targets) and "not a number" can't exist. One enum for what an action does (send, set, hold, step), so a "Step" with a rest or a "Hold at" with a
    "Sends" can't be written.

*The wire*, SideStick to the add-on, numbers in the value's unit:
15. - `put flaps_set 33`: a "Set to". Not the word `set`: the add-on says `set …` to us for its readings, on the same link and in the same log.
    - `start axis_left_brake_set 60`, `stop axis_left_brake_set`: "Hold at" is today's held command with a number, so the stops at Off, a switch
      and a lost game, and the telling again at a connect, are there already. A second `start` changes the number.
    - `step heading_bug_set 5` (`wrap` after it if ticked): as agreed on the stepper.
    - `axis <key> <-1 to 1>`: unchanged, over the range.
    - Paused: `put` and `start` go ([K12](EDGE_CASES.md#output-risks)), a `step` is dropped by the add-on.
16. **Two buttons holding one value** (brakes 50 % and 100 %): the last pressed wins, the other takes back when it's let go. The engine works it
    out: one number per held value.
17. **A step needs a short memory in the add-on.** It adds to its reading, but two clicks inside one sim frame both see
    the old one. So its last target counts until the sim has had two frames to answer, then the reading again. Longer, it would run past a plane's own
    end (the 172's elevator trim stops at -46 %) and the way back would seem dead. All the "Step" readings are asked once a frame from the connect
    (a dozen numbers inside the add-on, none on the wire), so the first press has one. No reading yet: the step is dropped.

*An axis and a button on one value* (points 5 and 8 of the pass):
18. **A real move: 2 % of the travel**, from where the axis stood when the button acted, not from its last value: a jitter never adds up,
    a slow turn does. Past it, the axis is followed as finely as ever, until the next button. Until then its values are kept, not sent. The add-on does it
    (`axes.rs`, pure, tested): it alone sees the axis, the button and a new flight. While a "Hold at" lasts, the axis waits; let go, it takes back at once.
    2 % is a first number, to try by hand.
19. **A new flight or a sim started again sends every axis again**, as today, and what's held; a "Set to" isn't sent again (the flight starts from its own).
20. **An axis nobody drives any more** (its device unplugged; its mode left: kept, EDGE_CASES M20) goes to its `rest`, as a vJoy axis (1). The engine's -1 to 1 becomes the value's
    range in the add-on, its `rest` too.

*A "Hold at" as the app stops* ([K11](EDGE_CASES.md#output-risks)):
21. Off sends each `stop` before the add-on's stdin closes; a crash closes it, and the add-on lets go of what it holds by itself, both as built for "Brakes".
    Let go at that moment means the rest, not the axis (it stops too): the brakes off, the spoilers in, the throttle at idle. Left: the add-on itself
    dying while it holds one: what held commands need (the stops owed sent when it's back) covers these too,
    to do in (b).

*The three performance questions*:
22. (1) **Nothing new on every update**: "Set to" and "Step" are edges, as a command; "Hold at" is the held commands' level with a number; a step held down wakes
    the engine 10 times a second, only while held (a late wake steps once, never a burst). The benchmark profile gets one of each. (2) **No new thread or
    wait**; one line per step or set; the add-on reads a dozen more numbers per frame, in its own process. (3) **The budget unchanged**.

*In the catalogue*:
23. The measured values become addable, the others stay grayed ("not measured yet"). **In the starting list**: the four axes as today and the
    two brakes in place of "Brakes"; the rest through "Add a control…", so the list doesn't double. A value shows both icons, a button and a curve (a light the button only).

*The build*, three PRs, each green on its own:
24. (a) **the core**: the file, the profile, the engine (set, hold, step and its repeat), the catalogue's side, the fake add-on taking them, tests and benchmark;
    (b) **the MSFS add-on and the app's wiring**: the table, the reading set directly, the steps, the real move, the throttles, Off; tried on the 172 with a
    hand-written profile; (c) **the GUI**: the editor as the sketch, the macro step and the cycle row, the catalogue, the brakes' recipe; the test.
    (a) and (b) both have what they need from the sim.

**The answers on 6 to 24** (after the sim tests). **All agreed**, with what's added below; nothing
here asks for another measure before the build.
- **6, one event per thing: agreed**, the table as it stands. **The twins go in the file**: `same = ["AXIS_FLAPS_SET", …]` in
  `[[value_command]]`, else SideStick can't say "the same as FLAPS_SET". The same line keeps a user's catalogue right when we
  change an event: `[addon.placed]` and `removed` know a control by its event, so a throttle removed or moved as
  `AXIS_THROTTLE_SET` would come back, or go back to its category, once it's `THROTTLE_AXIS_SET_EX1`. An ID found in a `same` is
  that control. **Dropped since**, 2026-12-29: no name is grayed ("Every control we know…", below), so SideStick no longer uses `same`; an older
  add-on's is read and ignored.
- **7, the reading set directly: agreed**, the altitude only now that the trims have their `…_EX1`. The vertical speed's least step 100.
- **8 agreed** (the pass' point 1 reads "measured on the 172, the spoilers on the A320neo"). **9 agreed.**
- **10, the two brakes: agreed**, the recipe as decided. The old `brakes` stays in `addon.toml` with `hidden = true`: in no
  catalogue and no menu, named "Brakes" on a button that has it, **without "Add to my catalogue"** there (nothing to add). It is
  two holds at 100 % for point 16, so it and "left brake 60 %" follow one rule.
- **11, the sketch: [value-command-rows.html](gui/value-command-rows.html)**: the button's line without
  "Hold at"; a cycle's "Add row" copies the last row's command; the closed card says a command its rows share once.
- **12, the file: agreed**, with `same` (6, dropped since), `hidden` on a `[[command]]` (10).
- **13, the profile: agreed**, three things to say: (1) **a value named with no number** (a hand-written file) is orange and
  sends nothing, never 0: a throttle or a trim put to 0 is what `takes_value` guards against; (2) a number out of the range is clamped,
  **but on a value that goes round it goes round** (360 on the heading is 0, not 359); (3) no copy of a value travels in the profile
  (`[[typed]]`): the first version has ours only, a PC whose add-on lacks it shows it missing, orange.
- **14, whole thousandths: agreed.**
- **15, the wire: agreed**, `put` too. Three cases to fix in words: a second `start` with another number must reach the sim (today a
  start told again sends nothing new); a `put` or a `step` on a value **being held is dropped**, the hold wins; a `put` while an axis
  drives the value is a button's act like a step (18).
- **16, two holds, the last pressed wins: agreed.** With the general throttle and `covers`, it's per engine: "full" held on the general
  one, then 30 % held on 1: engine 1 at 30, the others full. Only the add-on knows the engines, so that part is worked out there.
- **17, the step's memory: agreed**, two frames.
- **18, a real move, 2 %: agreed** as a first number to try by hand. **One gap: a button isn't the only other hand on a
  value.** The sim's own autopilot turns the elevator trim, the user's `ELEV_TRIM_UP` buttons do too (a plain command, not a
  "Step"), and a wheel's jitter at rest would then send the wheel's old place and undo them. So **for a value read for "Step"**: its reading
  moving while the axis has sent nothing for half a second counts as another hand and the axis waits for a real move again. Judged on
  the reading moving, never on "reading differs from what I sent": the 172's trim stops at -46 % whatever the wheel says. By reasoning,
  not seen on the sim: to try in (b), a trim wheel bound, the autopilot holding an altitude.
- **19 agreed. 20 agreed**, by point 1's rule. To know: it covers a lever **unplugged in flight**, so a mixture lever gone past the
  grace period (9 s, [D15](EDGE_CASES.md)) stops the engine, as it would through vJoy.
  **Kept so** (9 s is enough to understand that the controls are lost and pause the game).
- **21, 22 agreed.** The stops owed after the add-on's own death go in (b).
- **23 agreed**: `add_control` and the grayed lines ask "is it one of the add-on's `[[value_command]]`" before `takes_value`.
- **24, three PRs: agreed.**
- **The throttle's event**: `throttle` sending `THROTTLE_AXIS_SET_EX1` is one line in `list.rs` and one in
  `addon.toml`, measured on both planes and it moves the A320neo's own levers, where `AXIS_THROTTLE_SET` moves its engines only. **Built, and flown**
  on the A320neo, the 172 and the CJ4: the levers follow, the detents and full power reached, Off back to idle, all good.

**The probe's `--write` and `--gentle`**: a write is put back
whatever ends the watch; the throttles are cut on drop, refused without the parking brake, stopped as soon as the plane moves.

**The two sim tests, run** (MSFS 2020, no SideStick running; the probe
and its `--write`):
- **The brakes** (the 172, engine off, the parking brake released; it was what spoiled the first measure). Left and right the same, the number sent twice (25 %)
  read the same twice, both back at 0:

  | Sent (of the event's range) | 0 % | 25 % | 50 % | 75 % | 100 % |
  |---|---|---|---|---|---|
  | Brake read | 0 % | 25 % | 27 % | 53 % | 100 % |

  A curve, not a line; the reading can't be set directly (refused). **Not an MSFS sensitivity curve on the test PC** (the stock control profiles come with some):
  measured again with the user's own presets removed, only the default ones left and no curve on a brake seen there: the same numbers to the last digit. So the sim's or the plane's own; which one,
  not checked.
  So: full and off are exact ("Brakes" today is right), "Hold at" 60 % means 60 % of the pedal, not of the braking. **No "Step" on the brakes**: the reading doesn't
  say what was sent.
- **Writing an `L:` name works** (the A320neo, iniBuilds', engines running, parking brake set; the panel's windows seen to follow):
  - 1 written to `L:INI_HEADING_DIAL_UP_COMMAND` or `…_DN_COMMAND`: heading ±1°, the name back to 0 by itself within 60 ms. `L:INI_ALTITUDE_DIAL_…` the same, ±1,000 ft.
  - 90 written to `L:INI_HEADING_DIAL`: the heading goes to 90 and holds. A real "Set to".
  - `AUTOPILOT ALTITUDE LOCK VAR` set directly to 12,000: back to 10,000 at the next frame. No name taking an altitude was found in its files: clicks only.
  - **The sim's own readings follow** (`AUTOPILOT HEADING LOCK DIR`, `AUTOPILOT ALTITUDE LOCK VAR`), so what the user sees is right here too.

  What it means: that aircraft's autopilot can be driven after all, by its own names. It belongs to the user's own values (points 12 to 14 of the pass, the next step): **a name
  of theirs, written**, as a number (the heading) or as a click (a 1). Not in the first version, which has our measured events only. The write is the same call as point 7's, so
  (b) builds it once.
- **On the 172**: the two trims above; `STROBES_SET` on and off, set directly holds too.
- **The throttles on the A320neo** (engines running, parking brake set). Its own lever, by the angle it reads (`L:INI_AUTOTHRUST_TLA`, 0 idle, 25 climb, 45 take-off):
  - **Listening to MSFS** (nothing sent): two real levers through vJoy, bound in the sim to "Throttle 1" and "2". MSFS sends **`THROTTLE1_AXIS_SET_EX1`** and `2`, -16384 to 16384; the
    plane's levers follow at once, idle to take-off, detents included.
  - **The same event sent by the probe** (`--gentle`), beside the one our add-on sends today:

  | Sent, 30 % for 2 s | Engine 1 (N1, idle 19.7) | Engine 2 (N1) | The plane's levers |
  |---|---|---|---|
  | `AXIS_THROTTLE_SET` (ours today) | 33.8 % | 33.7 % | **stay at idle** |
  | `AXIS_THROTTLE1_SET` | 33.6 % | 19.6 % | stay at idle |
  | `THROTTLE_AXIS_SET_EX1` | 21.7 %, rising | 21.8 %, rising | **both move**, 3.1° |
  | `THROTTLE1_AXIS_SET_EX1` | 21.5 %, rising | 19.8 % | 1 moves, 3.1° |
  | `THROTTLE2_AXIS_SET_EX1` | 19.6 % | 21.8 %, rising | 2 moves, 3.1° |

  So **the first list's throttles are the five `…_AXIS_SET_EX1`**, as above, and today's axis (`throttle`, its key kept) changes to the general one with (b). 10 % is inside the stretch where the
  plane's levers stay at idle.
  - **A lesson for the next values**: listen first to what MSFS sends for a bound axis, then send that.
- **The fine trims on the A320neo**: the aileron `…_EX1` is the same line as on the 172; the rudder's is ignored, as the other rudder trim there.
- **The new throttles on the 172** (engine off): `THROTTLE_AXIS_SET_EX1` and `1` exact, 10 % sent reads 10.00, 30 % 30.00, 0 % 0; `2` does nothing on its one engine, as it should.
- **Left to measure**: nothing the build waits for.

**As built, the core** (PR (a) of point 24; the MSFS add-on's file is untouched, its values come with (b)):
- **A control and its number stay apart**: `GameCommand` is the control alone; what a button does is one enum beside it (`Act`: send, set,
  hold, step; `game/value.rs`), a macro's step and a cycle's row having a smaller one with no "Hold at" (`StepAct`). So a held number that
  changes (a live edit, another button) is a second `start`, never a `stop` between: the brakes don't let go.
- **A value is never sent without its number**, on every path: at prepare (no place in the engine), in the wire's verdict (`NoNumber`,
  counted as a drop), in the seed (a plain command's line for one is passed over) and in the naming (`map`, never for a value).
  `Profile::value_problems` lists each place with why (no number, takes none, a choice its add-on doesn't offer): **a finding, the profile
  still loads**; the session log says it for now, its orange line and its words come with (c).
- **`addon.toml`, one field more than point 12: `start = true`**, the values in the catalogue from the start (point 23); the others are added. An added
  one is kept by its category alone (`[addon.placed]`), never as a line under `[[addon.typed]]`: an older SideStick reads the same file and would send it
  with no number. `least` is 1 when not said. `rest` left out: 0 when it is inside the range, else the low end (point 12's rule, said once).
- **A value goes by its key on the wire and in the engine**, whatever the profile calls it: its event or the key; an axis too
  (`game_axis = "FLAPS_SET"`, an old key still read). The profile keeps what it says. The values an axis can drive are also in the add-on's
  axes, so the routes and the rests at Off work as they did. **Two levers merged onto one count from the bottom** if it rests there (T12).
- **"Only to a format 10 add-on"** is "only to one that lists the value": an older one lists none, so it is never told a `put` or a `step`.
- **A step held down**: 0.4 s, then 10 a second (the validated sketch's pause). A button held repeats, and **an axis as long as it is in its zone** ([K15](EDGE_CASES.md#output-risks)): a small stick as a trim rocker. A hand-written toggle, a click and an inverted button step once each time they come on. A step under `least` becomes `least`; a `step = 0` is refused as the file is read.
- **A `put` or a `step` on a value being held is dropped by the engine** (answer 15). What `covers` adds to that is the add-on's, with
  "the last pressed" per engine (answer 16): (b).
- **A device's brief dropout** ends a held step and a hold; back, they wait for a new press, as held commands do.
- **`hidden` on a command**: in no catalogue; its name on a button that has it, without "Add to my catalogue" (answer 10): (c), with (b)'s file.
- **Performance**: `main` and this side by side, three rounds, no difference past the noise (real-sized: 77 and 75 µs with every input
  moving, 33 and 34 with one). The benchmark profiles have a set, a hold and a step held; the step skip's walks too.

**As built, the MSFS values** (PR (b) of point 24; tested in MSFS 2020 on the Cessna 172 and the A320neo, all good, the 2 % kept):
- **One place decides** (`src/values.rs` in the add-on's repo, pure, in place of `axes.rs`): axis, "Set to", "Hold at", "Step" and another hand in the sim on one value,
  each told who has it now. `simconnect.rs` only sends. "Brakes" is two holds there; `held.rs` keeps the repeats alone.
- **Per engine**: the general throttle's rules are worked out for each of the four engines, and it goes out as its own single event whenever it alone drives them,
  engine by engine only when one follows something else.
- **The ranges the design left open**: speed 0 to 400 kt, vertical speed ±5,000 ft/min, the baro 950 to 1,050 hPa (all as measured), the altitude 0 to 50,000 ft (the
  sketch's). First numbers not in the design: speed 1 and 100 kt, vertical speed 100 and 0, the baro 1 and 1,013, trims 0.2 % and 0.
- **Every control we know and can drive is the user's to pick.** No name is held back or grayed as "the same as" another, in this add-on and in the next ones: what each moves depends on the aircraft
  (`AXIS_MIXTURE_SET` does nothing on the A320neo, `AXIS_ELEV_TRIM_SET` goes the other way there, on the TBM 930 every throttle moves the power alone: COMMUNITY.md). We choose what's in the menus from the start, we
  say what we measured, we don't decide for them. So MSFS's list has no `same` any more, SideStick can't gray a name for it either and each of those names is a value of its own. What it replaces: "one event per thing" (point 6 below and above). What it costs: a
  button and an axis on two names of one thing don't know about each other. The `…_METRIC` ones were never twins: another unit.
- **What "goes to its rest" gives an axis on the autopilot or the baro** (point 1's rule): 0°, 0 ft, 0 kt, 950 hPa at Off. Nobody is likely to put these on an axis.
- **A new flight told apart from a menu**: `SimStart` comes for both. After a flight or an aircraft loaded, every axis takes back and is told again (point 19); else only what
  drives now is, so a menu never undoes a button.
- **An axis no profile drives any more is let free**: one word more on the wire, `free <key>`, once the engine has it at its rest. Without it the add-on told that rest
  again at each new flight, and a mixture lever of an earlier profile would have stopped the engine of the next plane. Not for a mode left: its profile still drives it.
- **An axis gives way to another on the same engines** ([K16](EDGE_CASES.md#output-risks)): the pairs come from `covers`; per step, one nothing drives while the
  other is driven isn't sent any more (`Outputs::game_yields`), the add-on told `free` at once, after the new values. There, `free` hands what the axis still moved to the other axis on it, to the rest with none.
- **Another hand** (18) is judged on the reading only while the sim runs, by the value's smallest step (0.1 % for a trim). **Not flown yet**: a trim wheel against the autopilot.
- **The stops owed** (`crates/app/src/stops_owed.rs`): only after the add-on's own death, only for what it was told to hold; a stop written less than a second before is told
  again. The add-on takes a `stop` for something it doesn't hold as "let go". Not covered: Off pressed while the add-on is dead (nobody left to tell). Tried in MSFS: the add-on killed with the spoilers held, let go meanwhile, in as soon as it was back.
- **Known and small**: after the add-on's own death, two holds on one engine are told again by name, not in the order they were pressed.
- **Performance**: nothing on SideStick's hot path (the axes' "driven" is looked at on a switch or an edit); no new thread; in the add-on's own process, nine readings a sim frame.


**As built, the GUI** (PR (c) of point 24):
- **One line for three editors** (`value_form.rs`, pure, tested on MSFS's own `addon.toml`; `value_ui.rs` draws it): the choice, a step's Up or Down, the number.
  A button's editor adds its sentence, "Wrap around" under it and "Sends"; a macro's step and a cycle's row have no "Hold at". A value with one choice shows it as
  plain words, nothing to pick.
- **A value is never added without its number**: "+ Add", another control picked in an editor, a new step or row start with the add-on's first choice and number.
  A cycle's new row on the same control as the last row's starts with that row's number, another one with its own first.
  A look at another choice loses nothing: each keeps its number while the editor is open.
- **The number**: dragged or typed, in the value's unit, a point for the decimals in every language (the number zones' rule); typed, it goes in as the field is
  left (else "1013" is clamped at its "1"). Past an end: the end; on a heading, round.
- **The sentence says the release both ways** when an axis of the profile drives the value too ("takes back", or the rest in a mode where none does): the axis may be
  another mode's. The rest is said as a number (0 %), not "the brake is off": the add-on's list has no words for it. An engine's throttle and the general one count
  as the same thing there (`covers`).
- **One control whatever its name**: a value by its event or its old key is the same one in the menus, the cards and the editors. **An axis is written by its event**
  (point 13), so a profile may now say one axis two ways: who wins (C10) and an output's Delete and order go by the control, not by its spelling.
- **"Add row" lists each add-on by its name, opening its catalogue** as "+ Add" on a button. **A macro's "Add entry" the same**: the kinds, then the add-ons.
- **One list and one card for both** (`target_ui.rs`): a macro step's and a cycle row's card is a title ("Key", "Row 3 · MSFS"), its setting, Done and Cancel, as big as
  they are. The kind is picked in the list only: no tabs in the card any more, nor its one size for all; another kind is another step. **Cancel or Escape** puts back what was there as the card opened, one just added gone.
- **The catalogue**: two columns of icons, a button's and an axis's; a value has both, a light the first only, the ailerons, elevator and rudder the second only. One we
  haven't measured shows both, grayed. A click says what one takes.
- **What sends nothing** (`value_problems`) is orange on its card; in a macro or a cycle the card says a step or a row does, and the list shows which. The editor
  picks no choice for it, so a click on one mends it; "Remove its number" on a command that takes none. Opening the editor changes nothing by itself.
- **"Brakes"** keeps its name and works on the buttons that have it, without "Add to my catalogue".
- **Performance**: nothing on the engine's path; the menus carry the add-on's values once per view, shared.

### The waits on the game: the planning pass

Point 4 above made concrete, the step right after "Output to the game". Its rules are the
ones already decided: the fallback, lost and quiet (M15: a wait gives up when the game stops answering), a newer press
cancelling the older wait on the same game input (the six points, point 3). **For the review**, not built
yet. The GUI is simple, the engine's change is the real work (below).

1. **The GUI**: when the profile uses a game's add-on, **a wait row in the macro-like editors** (the macro
   editor, the LED action lists) **gets a link icon**. It opens **the add-on's inputs** (what the game reports: the
   same list as "Follows" and the conditions, "Your names" and the catalogue's field; not its commands, which are what
   we send).
2. **A wait reads an input and a value**: "Until Gear is down". A yes/no input waits for "on" by default. **A number
   waits through one of the user's named values** ("Type a name"'s Values: "Airspeed: fast"), never a number typed in
   the row; that also covers a game with no "moving" state.
3. **The wait's time becomes its fallback**:
   linked, the row reads "Until Gear is down, or 3 s". The game alive, its answer wins; lost or gone, the row's time
   runs and the list carries on; **quiet freezes the wait** (the review point 2). The same field, a new meaning: nothing new to learn.
4. **A maker's limits** ("Output to the game", point 5): a wait on a Star Citizen input works in LED lists; in a
   macro, the commands after it are grayed with the reason.
5. **The engine's change, the real work** (the review above): a macro today is a fixed
   timeline (where it is depends only on the time since its start); a run with a wait keeps its own state (its step,
   waiting since when) and moves on when the game answers or the fallback runs out. **An LED list becomes live only
   when it holds a wait**: the others stay worked out at load, their fast path unchanged. Tests on both.

*The three performance questions*: (1) **not on every update**: a run with no
wait costs what it does today; a waiting run is looked at only when its game input changes (about 17 a second) or its
fallback runs out, one comparison each; a stick at 600 updates a second never touches it. The benchmark profiles get
a macro and an LED list with a wait. (2) **No new thread, wait or I/O**: the fallback through the engine's timer
(`next_change`, as a pulse's end), the telemetry already wakes the engine; `run --stats` gets the waiting runs' count,
so a stuck one shows. (3) **No budget change**: thinking is about 0.01 ms of 0.5 ms. The cost is the code's complexity,
not the CPU: where the review and the tests matter.

**The first review** (read against `Macro`, `MacroRun` and the LED plans as built;
**proposals**, the ones settled marked):
1. **A wait the game never answers** ([Q12](EDGE_CASES.md#macros), open; **Decided**): the game alive, the
   row's time never runs (point 3), and the button can't start its macro again while it runs (Q6): dead until Off.
   Proposal: its own next press ends the waiting run (letting go of what it held, Q9) and starts anew. The six points'
   point 3 is keyed on the game input, so it doesn't cover a second press of the same button.
2. **Quiet is not lost** (**Decided**): a sim paused ten minutes during "Until Gear is down" runs the
   fallback, and the macro carries on into a paused game. Proposal: quiet **freezes** the wait (the game isn't going
   on either), lost or gone runs its time; "live" again goes on waiting.
3. **A level, not an edge**: a wait whose value already holds at its start passes at once ("Until Gear is down", the
   gear down). Said in the guide; "moving then down" still works as the gear moves for seconds.
4. **The read set**: an input read only by a wait must be in `Profile::game_reads` (the masked feed, a `watch` for a
   name of the user's), or its change never reaches the run. Tests on it.
5. **The engine shape**: **segments**. A macro's flat list is cut at each game wait; `Macro::at` and
   `next_change` stay as they are inside a segment, times counted from the segment's start; a run keeps its segment
   and that start (`MacroRun` gains two fields). A macro with no game wait is one segment: today's path untouched.
   LED plans the same: `PlanLed.at` and `until` per segment, "the end of the first wait after it" is a game wait's end
   when the run gets there. A light's "list's end at once" at a start (a mode entered while it holds): the list runs
   to its first game wait and waits, never jumped past.
6. **The repeat** (Q6's "every"): from start to start, a run still going finishes first: a wait lengthens a run, so
   the next starts at its end, as today. Fine.
7. **A wait inside a "held while" group**: the target stays held while the game is awaited (a key held for minutes).
   Proposal: allowed, the row's line says "held until Gear is down": the user's choice made visible.
8. **Presets**: a macro or LED preset with a linked wait used in a profile without that add-on: its time runs as the
   fallback (the add-on's inputs read as nothing). With
   [P22](EDGE_CASES.md#profiles-and-executables) the add-on is then away, a
   finding: the second review's point 2, below.
9. **Star Citizen** (point 4): a holdable's stop after a game wait is a command after a wait: grayed too, and K9's
   engine check covers it.
10. **Performance**: agreed in shape; the runs are a few, so a scan per step costs nothing, no index needed. The
   0.01 ms is measured again with a waiting macro in the benchmark profile, not assumed.
**Decided** (both as proposed): (1) **the button's own next press ends a waiting run and starts
anew** ([Q12](EDGE_CASES.md#macros) agreed); **the guide steers** an action with several outcomes (the gear moving,
then down or failed) **to LEDs on the add-on's inputs**, one plain LED setup per state, not a chained wait;
(2) **quiet freezes the wait**, lost or gone runs its time (replaces M15's "gone or quiet", above).

**The second review** (read against the catalogue, typed commands and
[P22](EDGE_CASES.md#profiles-and-executables) as built; **proposals**, the ones settled marked). The design
still holds and the first review's answers stand. What changed under it or wasn't seen then:
1. **Commands in macros aren't built** (**Decided**, the order). A macro step presses a vJoy button, a key,
   the mouse or a device button (`macros::Target`); a game command is a button action only. Yet the waits' own example
   (send gear down, wait until it's down, then the lights) and point 4 (the commands after a wait grayed for Star
   Citizen) need them. Proposal: **commands in macros first**, a small step of its own (a one-shot as a target, sent
   once at its tap's start, as the first output review's point 2 said), then the waits. Without it, a wait can only
   hold up vJoy, keys and LEDs.
2. **P22 and a wait on an add-on not in the profile** (**Decided**). At runtime nothing conflicts: an away
   add-on's inputs read as nothing, its heartbeat too, so the wait sees the game gone and its time runs. The finding
   is the question: a wait reads the add-on, so a profile without it has it away (orange, listed). A macro or LED
   preset is shared on the PC, so a preset with "Until Gear is down" used in a Star Citizen profile flags it.
   Proposal: **P22 as it is** (the same as elsewhere: a device read without being in is a finding; one ⊕ or
   the wait unlinked fixes it). The other way: a linked wait is the one read that isn't a
   finding, its row saying "MSFS isn't in this profile: waits 3 s". [P23](EDGE_CASES.md#profiles-and-executables), open. Either way: the finding's places gain a macro row
   and an LED line (a link to it); "Remove from profile"'s red list names the waits too.
3. **What a wait can read: one condition**. A listed yes/no state and a
   named value ("Airspeed: fast", a name of the user's) reach the engine as a button, but **the add-on's own numbers
   don't** (airspeed from its list is a number, read through a number zone). Point 2's "through one of the user's named
   values" would leave them out. Proposal: **a wait reads what a condition reads**: a state, a named value, a zone or a
   number zone, with the condition's "is not" ("Until Gear is not down"). Same picker, same tests, same "read as off"
   when it's gone.
4. **The engine can't tell quiet yet**. It sees the add-on's values and its heartbeat input, which is
   there quiet or not. "Closed" is told (`game_closed`, gone at once, as M15 says). Proposal: **quiet becomes an input too**, beside the heartbeat, so the step skip
   and a recording's replay see it with nothing new. `Quiet::NoData` (Star Citizen's "no data from the server"): quiet,
   frozen like a pause? Proposal: yes, as the doctor shows it.
5. **When the row's time runs** (**Decided**, a word in the guide). Proposal: the time counts **only while
   the game is lost or gone**, added up, never while it talks or is quiet. "Until Gear is down, or 3 s" with the game
   alive 10 s and no answer, then lost: 3 s after the loss, not at once. The game never connected at the press: the
   row is a plain 3 s wait, so a macro works with the sim closed.
6. **A newer press and a running repeat** (**Decided**, [Q13](EDGE_CASES.md#macros), open). Q12 says the
   button's next press ends a waiting run and starts anew; Q6 says the next press of a repeat toggled by its button
   stops it. Proposal: **a toggled repeat stops** (its waiting run ends, letting go, no new run); any other waiting run
   starts anew. A preset waiting, pressed from another button: nothing, as today (one run per preset, Q1).
7. **The focus** (no change, said): the game losing the focus stops every macro (Q11), a waiting one too. A wait of
   minutes makes that more common (alt-tab while the gear moves). Quiet freezing only matters with the game in front.
8. **Where a linked wait is offered**: the macro editor (a button's macro, a macro preset) and an LED action's lists,
   on and off. **Not a cycle's rows** (a cycle already follows the game: step 5) **nor an LED setup's** (the guide
   steers states to them: one setup per state). **Decided**.
9. **The read set**: `Profile::game_reads` walks every macro (buttons', mounted presets', cycles' rows aside) and every
   LED action's on and off lists, so the waited input is fed (first review point 4). A test per place.
10. **A run's length is no longer known**: `Macro::length` ends a run and sets the repeat's next start; the GUI's macro try
   and the LED preview play a fixed timeline. Proposal: a linked wait counts its time there (the fallback, the most it lasts while the game is
   away); the editor's total says "at least" ("3.2 s or more"); the LED preview plays the fallback.
11. **The file**: a wait gains its link (`wait = { ms = 3000, until = … }`, the condition's own
   syntax). Build 11 reading it: to check whether it refuses the profile or drops the link (a plain wait) at its next
   save.
**Decided**: (1) **held commands and commands in macros are built first**, then the waits;
(2) **P22 as it is** ([P23](EDGE_CASES.md#profiles-and-executables) agreed: a linked wait on an add-on not in the
profile is a finding like any read); (5) **agreed**: the time counts only while the game is lost or gone; (6)
**agreed** ([Q13](EDGE_CASES.md#macros)); (8) **agreed, and the link is offered only on a wait already there**: the
user adds a wait as they would without the add-on, then links it to the add-on's telemetry (the link icon on that
row).
**The answers to the other points**: (3) **a wait reads what a condition reads**
(a state, a named value, a zone or a number zone, with "is not"; the same picker); (4) **quiet becomes an input**
beside the heartbeat, so a wait freezes on it; `NoData` is quiet, frozen too; (10) **a linked wait counts its fallback**
in `Macro::length` (the repeat's next start), the editor's total says "3.2 s or more", the macro try and the LED preview
play the fallback; (11) `wait = { ms = 3000, until = … }`, the condition's syntax; **build 11 refuses such a profile**
rather than dropping the link at its next save (a silent loss). **Built
after held commands** (all commands first).

**As built, the core**:
1. **A link is kept by name**, not by input number: `Until` (a game state's value, `game` + `state` + `is`, or a zone by
   its name) with `not`. A macro or LED preset is mounted in other profiles, where a number would point elsewhere;
   the profile numbers the names at load (from the add-on's seed, the one numbering, when a wait is its only reader)
   and at a preset's mount (`Profile::number_waits`), so the wait is fed and `game_reads` has it. **A zone by its name**, not its ID plus `was` as a condition's: a zone's ID (`z1`) is the
   profile's own, so a preset would land on another zone of the same ID. A zone renamed and a name of the user's
   renamed (its word too) take their waits along; a mounted preset's copy follows, the preset itself doesn't (as a
   command renamed in a macro preset). A zone gone: the wait reads nothing, its time runs (no
   finding of its own yet).
2. **The file**: `{ wait = { ms = 3000, until = { game = "msfs", state = "gear", is = "down" } } }`, `zone = "Fast"`
   instead of the game's three, `not = true`; the same in an LED line. Build 11 refuses the step (unknown field), so the
   profile, as decided (answer 11).
3. **Macros: no segment lists**: the flat timeline is kept, a linked wait in it at its fallback's length (so
   `Macro::length` counts it, answer 10, with nothing more). A run keeps an anchor and its place on the timeline there:
   frozen, it keeps its place and doesn't wake; answered, its place jumps to the wait's end; lost or gone, the timeline
   runs (the fallback). The repeat counts its "every" from the run's real start. A late step never carries a run past a
   wait's start (nor its end while the game talks); a wait answered at once, or two in a row, pass in one step, the
   steps after them played once.
4. **LED lists: segments** (a blink's start must never move, so the macros' trick doesn't fit): each line
   knows its segment, its times from the segment's start, known once the wait before it is over; a line before a linked
   wait ends with it. A list with none is one segment (the fast path: one comparison per LED). **The list's end at a
   start** stands at the first linked wait at once and each segment shows its end; it waits there, never jumped past.
   **A condition's light plays a linked wait as a plain one** (an LED preset holding one, used as a light): the link is
   offered in an LED action's lists only (point 8).
5. **What a wait reads** (a link that can't be read uses the user's time): only while the game talks (never "off, then `not`", or "Until Gear is not down" would pass at
   once with the game gone). The game talking without the name (not set yet, or unknown to it): its time runs, as away,
   rather than a wait that can never pass. A zone on a stick (no game under it): a plain wait.
6. **Quiet is an input** (answer 4): `QUIET`, button 0 of the game device (names count from 1), fed beside the heartbeat
   while the add-on says `quiet` (`no-data` too).
7. **Q12, Q13**: a run frozen at a linked wait (the game there, not answering) is ended by its own button's next press,
   which starts it anew, or stops it for good when that press toggles its repeat. Its fallback running (the game away)
   or before the run reaches the wait, a press does nothing, as on a plain wait (Q1).
8. **P23**: a linked wait's add-on not in the profile is away, its button a place in the finding (`go::addons_away`).
9. **Not built**: Star Citizen's commands after a wait grayed (point 4, K9 still open: the add-on's list has no maker's
   limit yet).
*Performance*: the benchmark profiles' repeating macros and every twentieth LED list wait on the game, its heartbeat
fed (frozen, looked at each step).

**As built, the app and the GUI**: `run --stats` says `waiting N` (the most runs standing at a wait on
the game at once), the session log's minute line "up to N macros waiting on the game". A wait row (the macro editor's,
an LED action's two lists; never a cycle's row, an LED setup or a condition's light) ends with a **🔗**, faint, shown when
the profile has an add-on with states or zones (P22), or on a wait already linked. Its menu: "Wait until it's not" on top, there
before a pick too and a tick keeping the menu open (tick it and pick in one go), "Unlink: a plain wait" once
linked, then each add-on › its states › their values (the user's names under "Your names"), then "Zones" (those on its
values and numbers). The icon two linked ovals, drawn (the font's 🔗 unreadable). **"Until" only**: "while"
dropped (when the motion matters, deployed or failed, the LEDs go on the add-on's inputs, not in a
stick's action). Linked, the row reads "until Gear is deployed or 3000 ms", in a "held while"
group "held until … or" (point 7); "Gear" the add-on's label for it. **No comma before "or"** (our rule). **Not built**: the editor's total "3.2 s or more" (answer 10): the macro
editor shows no total today, so nothing to add it to; "▶ Try it" and the LED preview play the fallback (the timeline's
length).

**The review of held commands** (read against the engine as built, the output review's points 5
to 11 and K11; **proposals**, the ones settled marked). The five calls fit; what the build needs settled:
1. **A held command is a level in the outputs**. One-shots stay events (`Outputs::game`, never merged);
   a held command becomes **a level the app compares from step to step**, as vJoy's buttons (call 2's count is that
   level). Then every path that lets go already gives the stop for nothing: a macro stopped (Q9, the focus, Q11), a
   device's dropout (outputs neutral, D15), a mode left, a live edit, a switch, Off. As events, each of those would
   need its own stop: one forgotten leaves the game held. The wire: `start <key>` and `stop <key>` (point 7 of the
   output review) for both marks; the add-on knows which repeats.
2. **A stop is never dropped**. Today a command the add-on can't take (lost: no heartbeat for 1 s) is
   dropped and counted. A dropped stop leaves the brakes on or the boost lit. Proposal: **a stop always goes into the
   pipe** while the add-on's process runs (it reads it when it wakes); a start to a lost add-on is dropped as today.
   And **the add-on keeps what it holds through a reconnect** (the game restarted, a new `hello`): it starts it again
   at connect, as it sends its axes' last values. The player is still holding the button: their decision, CIG's rule 1
   kept.
3. **Held at a start** (**Decided**): a button already held at Switch on, after a switch or when its device
   comes back. One-shots send nothing on an edge nobody made (as built). Proposal: **a held command the same: not
   started until the next press**. A vJoy button shows held at once, but a command isn't a level the game reads; it's
   an action nobody pressed (Star Citizen's boost lit at Switch on).
4. **"While held" through a pause** (**Decided**). K12: a paused MSFS plays a command at the unpause. The trim
   repeated every 100 ms through a ten-minute pause is 6,000 trim steps at the unpause. Proposal: **the add-on doesn't
   repeat while its game is quiet** and goes on when it's back (the button still held). A holdable's start and stop
   still go (K12 as agreed).
5. **Call 3's last words** (**Decided**, the wording): "in a held while group, held as long as the button is".
   A group holds its target while the steps nested under it run, not while the macro's button is held; a macro
   runs to its end after the release (Q6). Proposal: **a held command as a group's target is held while its group runs**,
   as a vJoy button there; "as long as the button is" is the button's own action (call 1), not a macro's. To confirm.
6. **A mark that changes under an action** ([K14](EDGE_CASES.md#output-risks), open): an add-on update marks a
   one-shot holdable, the user changes a typed command's mark or another PC's `[[typed]]` copy says another. Then
   a button's "Sends" no longer applies, a cycle row holds a held command (call 4: one-shots only) and a macro step's
   length changes meaning. Proposal: **the mark is read live from the list, never stored in the action**; a "Sends"
   left on a now-held command is ignored and said on its line ("held: starts on press, stops on release"); **a held
   command in a cycle row plays as a one-shot** (its start only) with an orange line, never refused (the profile
   still loads). The profile's `[[typed]]` copies carry the mark, so "Add it" brings it.
7. **Everything that looks for a command walks the macros too**: `command_games` (so P22's "away"
   and the findings see a macro sending to an add-on not in the profile, a shared macro preset above all),
   `sends_typed` and the rename (a step sending a typed command follows it), "Remove from profile"'s red list, the
   neutral outputs (a held command at rest). Today they walk button actions only. A test per place.
8. **MSFS has no holdable of its own**: its events are one-shots or repeated. **The brakes stand-in** (output point 3,
   agreed) becomes **a holdable the add-on lists** ("Brakes": start sets both brake axes full, stop rests them), done
   inside the add-on. A brake axis the user also maps fights it ([K10](EDGE_CASES.md#output-risks), as any two
   writers); the menu dims it as it dims a driven axis. The trims are "while held".
9. **The files**: a macro step's command as a button action's (`{ game = "msfs", command = … }` or
   `name = …`); `addon.toml` gets **format 8** for `start` and `stop` (an add-on of format 7 lists no held command:
   a holdable sent to it reads "not in its list"); a typed command's `mark` in `[[addon.typed]]`, read leniently, so
   build 11 sees a plain command. Build 11 reading a macro step with a command: to check whether it refuses the
   profile (as decided for linked waits) or drops the step; refusing is the honest one.
10. **Performance**: the level is a small map per step (a few held commands at most), compared as vJoy's
    buttons are; the benchmark profile gets a held command and a macro step sending one.
**Decided**: (3) **agreed**: a held command isn't started until the next press;
(4) **agreed**: the add-on doesn't repeat "while held" while its game is quiet; (5) **agreed**: a held command as a
group's target is held while its group runs, as a vJoy button there (replaces call 3's wording); (6)
**agreed, with one change** ([K14](EDGE_CASES.md#output-risks)): a held command left in a cycle row plays **its start
and its stop together, as a tap** (one trim step, a brief brake), never a start alone (K11: nothing left half done),
with its orange line. **The others**: 1, 2, 7, 8 and 9 agreed as proposed (build 11
**refuses** a profile with a command in a macro step, as a linked wait); idea 12's four agreed. The build: all
commands at once, then the waits.

**As built**:
- **The core**: a command's mark read live (`Profile::mark_of`: the add-on's list seeds `GameInputs::marks`, a typed one
  carries its own, `TypedKind::Command(mark)`, `mark = "…"` in `[[addon.typed]]` and the `[[typed]]` copies). A held
  command is `Outputs::game_held`, a set the app compares; a button's latch is set only on a real press edge, and an
  action the step didn't reach (a dropout, out of effect) is let go and waits for a new press (one rule for every
  skip path, rather than one per path). Commands in macros: `Target::Game`, a step `{ game = …, command = … }` or
  `name = …`; a one-shot sends once at its step's start (counted as wheel steps, `Macro::at_with_games`), a held one is
  held for its step. A cycle row: a one-shot at its click's start, a held one as a tap. The walks (`command_games`,
  P22's findings, `sends_typed`, the typed rename) see macro steps and cycle rows.
- **The wire**: `start <key>`, `stop <key>`; **`mark typed-4 while-held`** after a held typed command's `map` (at
  its first ask and at an add-on's new run), again when its mark changes; an add-on before format 8 ignores the word.
  `addon.toml` **format 8** for a held mark.
- **The app**: `Addons::hold` compares by name (a live edit keeping a command keeps it held: no stop and start;
  a profile switch lets go of it, a stop),
  stops before starts; a stop goes in whenever the process reads its stdin; the held ones told again at a connect; all
  stopped at a clean Off before the stdins close. Each step with nothing new costs a lock and a compare.
- **MSFS**: "Brakes" holdable (both `AXIS_*_BRAKE_SET` full, then at rest: -16383 to 16383 as the
  throttle's); the elevator trims "while held", **every
  100 ms** (the brakes' measured rate); none while the sim is quiet. **A typed "holdable" command is sent once on
  MSFS** (its events have no stop): the form's "Held" does nothing more there.
- **Not done**: a rename of one of your commands doesn't follow into a shared macro preset (its steps keep the old
  name: "not in its list" until edited); a cycle row's chip shows the command's key, not its name.
- *The three performance questions*: (1) on every update: the latch per held action, a compare of a small set; a macro
  step finds its command's place by a look through the profile's short list, only for runs with commands; the benchmark
  profiles got a held command and macro steps sending two; (2) no new thread, wait or I/O on the hot path: one more
  line through the add-on's writer per start or stop; (3) no budget change (the release benchmark passes).
- **The test**: **the fake add-on passed** (Boost held, nothing at Switch on with
  it down, two buttons as one, Trim up frozen in the fake's loading, a macro's and a cycle's command, the form's "How it
  acts"); two GUI fixes from it: **the macro step's editor a card of its own** over the macro editor (as the cycle's row
  card, one size for every kind, each kind's content centered), the cycle card's
  list in front. **MSFS 2020 passed** (Brakes full while held, the trims while held and none while paused, Off lets go);
  **the brakes set again when a flight or aircraft loads** (found in the round: only a reconnect did). Not shown: an
  add-on's page has no live values (older than this step; checked with an LED).
- **An idea from the test** (to plan): a "while held" command's **step
  set by the user from a default** (the trim's size per repeat), as a curve shapes an axis: the same thought as
  ["Encoder to axis"](#encoder-to-axis-steps-driving-an-axis). Not planned.

## The game state layer

Profile swaps used as modes get hard to follow, so: per aircraft, ship or game state
differences as **one more mode layer**, picked by the game telemetry. Answers a tester's "90 % the same" aircraft
and replaces the profile swap from the game.

**What the telemetry feeds**: "where am I / what am I flying" (pilot,
turret, ground vehicle, on foot; in MSFS the plane type) **defines the mode state**, the first thing a real add-on
should read. The rest of the telemetry goes to **displays** (read straight from the virtual devices) or to
**triggers in a device's action stack**. Who uses the mode state most: a smaller setup whose few inputs change role
with the seat; a rig with an input for nearly everything (and Star Citizen's own contextual bindings) needs it less.

1. **The layer**: between the default mode and the user's modes. The search order for an input's stack: the
   overlays, the base mode and its parents, **the active game state config**, the default mode. Who wins doesn't
   change (that's the point of it): a user mode beats the layer. The engine reworks the order on a change, as on a
   mode switch: nothing on the hot path.
2. **Configs**: each ("Twin engines", "Turret") is a mode in that layer, holding only its differences. **One active
   at a time**, picked from the telemetry. **No children**: configs are flat.
3. **Assigned to a list**, not to one plane: aircraft, ships or **game states** (Star Citizen's on foot, pilot,
   turret, ground), the user's choice, **in every game** with telemetry (the user does what they want within
   the restrictions; seats can also stay ordinary modes driven by telemetry states). An aircraft or state not
   assigned runs on the default mode (no config).
4. **Two configs matching** (in the Hornet's turret: "Hornet" and "Turret"): **the list's order is the priority**,
   the higher wins (it keeps the player's agency). The telemetry add-on ships an arbitrary default order;
   the user reorders.
   **What a config is used for: rows**: a list of rows, **any row matches, every value within a row must** ("turboprop + 2 engines"): a
   twin piston, twin turboprop and single turboprop, each value shared by two of the three, so no order alone tells
   them apart. One game per row. In the file, a one-value row keeps its form, several values are a table of states:
   `used_for = [{ game = "msfs", is = { category = "airplane", engine-type = "turboprop" } }, { game = "msfs", state =
   "category", is = "helicopter" }]`. A row that can't be told (no value, `state` beside a table) is a problem at
   load, never a row that always matches. The order between configs stays the priority, never "the most specific
   wins". **The pick waits 250 ms** before it's taken (EDGE_CASES M17): an aircraft's states
   don't all change at once.
5. **Liveries**: MSFS gives each livery its own title. Grouping them (a pattern, or the model rather than the
   title) is a refinement for us if SimConnect allows it cleanly; if too finicky, the user just clicks more (to
   check when the MSFS add-on is built: what it really gives).
6. **The GUI: a tab of its own on the actions page**, beside the mode tree: add, rename, remove, reorder,
   assign, select to edit. **Configs never show in the mode tree**: so nothing inherits from them or copies them,
   and no switch targets them (only the game picks). Editing a config, an input without a stack shows the default
   mode's, grayed; "override" copies from the default mode. A clear, deliberate place.
7. **No marker** in the mode tree for an input a config changes (dropped): understanding how
   modes stack is the user's.

**The tab, drawn and decided** (the sketch:
[game-states-tab.html](gui/game-states-tab.html), validated): **Modes | Game states**, two tabs at the top of the
actions page's left column, each with its gear; **one name for every game, "Game states"**; a config picked is a
lens as a mode is (that config over Default, the inputs it doesn't change grayed, Edit / Copy / New, its color in the
location bar and the stack's line); **the Game states editor**, a floating panel (Close) twin of the mode tree
editor, flat: the order is the priority, the side panel a mode's plus **Used for**: **one line per entry, its values
only** ("Airplane piston 2"), a pen and a bin on the right; **the pen opens the conditions editor** as built, an
entry's conditions the add-on's states, all of them true (no all / any switch, no Invert, no light, no Ctrl + press;
one value per state; Done with none left removes the entry) (the sketch redrawn). **A condition "Hornet is active"** is the "mode is active" condition, the configs listed
under the modes; **home's status line** shows the active config beside the modes, **the session log** a line on each
change. **Decided after the review**: a config **is a mode**, so the same rules: renamed,
colored and deleted by the mode tree's own edits, one set of names with the modes; **deleting one asks first** as a mode
does, naming what goes (its stacks, the "is active" on it, its LEDs). An entry's states are one add-on's, the current
game's (no cross-over); **two entries the same are one**. The trigger stays the entries (not a full conditions block:
no Invert, nothing but the game's states, so no button picks a config and no config picks another). While On, **the
active config is highlighted** in the tab as the active modes are in the tree. The session log naming the entry that
matched: later (engine work). The tab's walk: **once the module works as wanted**, not before.
The engine's part for later: an aircraft's name needs a text kind on the wire (a state's values are declared
up front, at most 64; MSFS has hundreds of titles). Built after the game telemetry's steps.

## The voice box: spoken notifications

The card turning from red to connected is good, but most users won't see it while in game. **The concept**: **every important notification the user can't see because
they're in game, said out loud.** It extends the in-game sound channel (DESIGN.md "Notifications", N2 exclusive
fullscreen, N6 VR); "voice lines (translated)" were a "later" there.
1. **A status line on reaching the game**: once, when the game comes to the front with its profile active
   ("SideStick on. Star Citizen profile. Telemetry connected."). An add-on connecting later (the game still
   loading) gets its own short line ("Telemetry connected"). A wrong profile heard is a problem caught at once.
2. **The reds, as they happen**, in words instead of a cue to decode ("Throttle lost", "vJoy stopped",
   "Telemetry lost"), and "back" after one ("Throttle back") to close the loop.
3. **Nothing else for now**: no chatter about blue or green events mid-flight. The rules of today's sounds hold
   (in game only, bursts, on or off per kind).
- **The voice: "nicer" if it's worth it**. The lines
  hold the user's own names (profiles, devices, add-ons), so a recorded voice can't say them: it has to be
  generated. Two candidates: **Windows' own voice** (no download, says anything, robotic; the fallback either way)
  and **a local neural voice** (Piper the best known: open source, offline; about 60 MB a voice plus a 10 to 20 MB
  runtime; each voice model has its own licence, some research-only: only clean ones). **No cost in game**: every
  line a profile can produce is generated ahead (at Switch on, again when a name changes) and kept; in flight only a
  ready file plays, as the cues today. All this to check before building.
- **First a listening test**:
  generate a few real lines ("SideStick on. Star Citizen profile. Telemetry
  connected.", "Throttle lost", "Throttle back") with Windows' voices and two or three Piper voices, English and
  French; pick by ear.
- **Later, maybe**: mode changes said, a "say" action in stacks and macros, telemetry warnings ("gear not down"),
  users' voice packs. Voice commands (the user talking) stay a maybe-later of their own.
- **When**: designed now, built after the MSFS add-on (the add-ons give it the most to say).
- *The three performance questions*: (1) not on every update: on notices only, a few a minute; (2) no wait on the
  hot path: generation at Switch on, playing in the sound worker or the notifier as today; (3) no budget change.

## The cycle: one button stepping through rows

**Points 1 to 4 are built**: DESIGN.md "The cycle" is the reference for them; what follows stays
for step 5 and the growth. **Step 5's engine is built**;
**its editor designed** (DESIGN.md "The cycle",
[cycle-sync.html](gui/cycle-sync.html)) and built.

The idea: **a new kind in the action stack, a list of rows played one per press, in turn**. The case: an
airliner's gear lever has three positions, not two (the 737's UP, OFF, DOWN); on one button, rows vJoy 21, 22 and
23: a press sends 21 and arms 22, the next sends 22 and arms 23, the next 23 and arms 21 again. Joystick Gremlin had
the same idea (its "Chain" container). It generalizes what we have: `toggle` is a cycle of two on one output, the
LED action's "Press / Press again" a cycle of two lists (not merged now).

1. **Rows are containers, as the macro's**: what a row sends is the user's. **The first build: a single
   button per row** (a tap), to keep it easy on us; the rest is for when the cycle grows (below).
2. **Row 1 is armed at load** (the profile's load, so a profile switch too).
3. **A hold re-arms row 1, silently** (nothing sent; a hold that drops the gear by surprise is worse than
   one more press). So a cycle's step fires **on release**, as any button with a long press (DESIGN.md "short / long
   press", up to 300 ms later): the editor says so.
4. **No display of the position**: the live output shows the clicks.
5. **Step 2: synced to the game** (the same idea as "macros that wait for a state", above).
   Each row can be **tagged with the game state it produces** (row "Down" ↔ gear handle down): when the game says
   it, the next press plays the row after. **On a change of that state only**, never each reading (a quick double
   press isn't undone while the game catches up); a state matching no row ("moving") or no telemetry: the plain
   counter. The hold to reset stays, for games without telemetry. **Accepted limit**: MSFS's standard gear
   handle reads up or down; a three-position lever is the aircraft maker's own variable, so syncing on it waits for
   the user's own variables ("Type a name", the first of its layers to build).

**For when the cycle grows** (kept for later): a row as a macro's steps (keys, several targets, waits);
then a press during a row still running **waits for it to end** and plays the next (never lost, never
overlapping). A long press for the previous row is out: the hold resets.

**Settled in the review**:
- **A long-press action already on the button**: the cycle's reset **gives way** (the hold is the other action's; the
  editor says so), not refused: tap = cycle, hold = a temporary mode is what short / long exists for.
- **The reset hold is 600 ms**, the cycle's own (a slow gear press isn't a hold), not `press_ms`: a release before it
  steps, after it re-arms row 1, nothing sent.
- **A cycle on a zone's virtual button: refused** for now (resting in a zone reads as a hold).
- **Modes: cycles with the same rows on the same input share one position** (a child mode overriding the button
  doesn't put the gear out of step at a switch; resolved at prepare, nothing per update). A toggle has the same gap:
  a line in [O11](EDGE_CASES.md#mapping-evaluation).

**The details**: offline, a profile switch and
conditions as a toggle (O11), a live edit of the rows resets it; a quick double press gives **each row its own click**
(O6's queue), never lost; a new `long` edge on release in the press tracker (no new wake-up). **The file**: `rows = [{
steps = [{ vjoy = 1, button = 21 }] }, ...]`, each row a table of macro steps from day one, so step 5's tag and the
growth need no new format; **until the cycle grows, a row of more than one tap is refused when read** (the
file never says more than the engine plays). **Step 5's engine before "Type a name"**, on the states we have (MSFS's
gear handle, the fake add-on), a row's tag any game input that's on (a state's value, later a number zone). The edge
cases (the long-press clash, the shared position, the double press) go to EDGE_CASES.md with the build.
**Step 5 takes every row tagged or none**:
the editor says why; a partly tagged cycle (the 737's OFF, which MSFS
doesn't say) waits for "Type a name"'s exact lever.

**A narrow one for step 5** (to weigh): a double press from Down sends Up then Stored; the game then changes twice and
each change re-syncs, so the cycle ends right once the game settles, but between the two changes it points at
Stored again: a third press in that moment resends Stored instead of Down. **Performance**: a counter per action, moved on a release; nothing on
each update, no thread, no budget change.

## "Type a name": a game input of the user's own

The first layer of the add-on's bigger list ("Type a name" first, the catalogue after). The case: an aircraft maker's own lever (the 737's three-position gear) for
the cycle's step 5. Facts it stands on: SimConnect gives back **one number (a float) per name**, nothing on what its
values mean; an aircraft maker's "L:" variables are read the same way since MSFS 2020's SU12; a name it doesn't know
comes back as an error (`UNRECOGNIZED_ID`), so the add-on can tell which.

1. **It becomes what it is**: always **read as a number** underneath, its kind by what the user
   says:
   - **values typed** ("0 Up, 1 Off, 2 Down"): **a state**, as Gear handle: game states, conditions, the cycle's row
     tags. A reading matching no value (1.5 while the lever moves) is no value, as "moving". No code of ours per
     typed state: its value is the one it equals.
   - **a range typed** (min and max): **a number with its scale**, read as 0 to 100 %,
     zones on it.
   - **neither**: **a plain number**, the default, zones give it its meaning (as Airspeed).
2. **Where**: **"+ Add…" at the bottom of the add-on's inputs**, a small form, the sim's own name first (the
   SimConnect name), its values or range; a unit optional and hidden by default ("number" fits "L:" variables; a few
   others want "bool" or "knots"). Once the add-on's catalogue ships, the name field suggests from it (the next
   section).
3. **Applied at once while On**: the add-on learns the new name live, no restart. Kept per PC in
   `bindings.toml`'s `[[addon]]` (`addon.toml` is replaced by an update).
4. **A name the game doesn't know**: its line in the add-on's inputs turns orange ("MSFS doesn't know this name"), and
   every place using it; nothing else breaks. **MSFS only knows for its own variables** (the probe,
   2026-12-18, MSFS 2020): a misspelled SimConnect variable or unit is refused, but **an `L:` name it has never
   seen reads 0, no error** (an `L:` variable is made when first asked), so a typo in an `L:` name never turns orange.
   **How the form helps**, two things, no new mechanism:
   - **The refusal says it**: with "Values", each new row takes the game's reading now, so a typo's rows all read 0
     and the second is refused as the same number twice. For an `L:` name reading 0 that refusal says why: "Both read
     0: did the lever move? Check the name."
   - **A gray hint under "Now: 0"**, in the form only (not on the line), for an `L:` name reading 0: "MSFS
     answers 0 to an `L:` name it doesn't have: move the control and watch." Both from the add-on's `addon.toml` (which
     names it can't check, and the words), as the form's other words (point 8): nothing MSFS's in SideStick.
   A range or a plain number gets only the hint (its zones just never fire). The catalogue's suggestions (next
   section) avoid most typos.
5. **A shared profile on a PC lacking the name**: the profile carries what it needs (the name, its values or range);
   the other PC shows it orange, as a missing button, with a one-click "Add it": the user decides (overwatch).
6. **Game-agnostic**: the form is SideStick's, the same for every add-on; an add-on says in its `addon.toml`
   that it takes typed names, and checks them itself. **Only where it applies** (Star Citizen's or DCS's list
   may be short enough to need no names of the user's).
7. **The user edits and removes their own names; SideStick never drops one**, else typos
   would leave a growing list of dead inputs. The add-on's own list always stays. Each name the user added (typed,
   or later picked from the catalogue) gets a **pen** (its form again) and a **bin** on its line, quiet icons as on an
   action's line in a stack. The bin asks first when a profile reads the name, naming it ("L:GEAR_LVR is read by 737
   Gear. Remove it?"); while On it's gone at once (the add-on told `forget`). A typo shows itself: a name the game
   doesn't know is orange on its line (point 4), the bin beside it. **A table SideStick can't read gets a line too**,
   orange ("Can't read this name: see bindings.toml"), with the bin, so a kept table is never out of reach.
   **Tester builds only** (a valid case for testers, who edit the file): **a version for everyone drops an unusable entry itself**, said in the session
   log, no line (built: gone from the file at its next save, `bindings.toml.bak` keeping it as it was). The form refuses what the engine refuses (`TypedProblem`), so only a
   file edited by hand, another build's limits or an add-on's update can make one. **A name of the user's that the add-on's own list
   comes to read too** (an update): the case is **the same
   game variable under two inputs** (the user's `GEAR HANDLE POSITION` and the add-on's "Gear handle"), not a clash of
   names (our keys are our own: that clash barely happens). A
   stack built on it must never be lost to a bin:
   - **Found by the game's variable**, not by our name: each of the add-on's own inputs says which variable it reads,
     and the match **ignores the spelling the game ignores** (the probe,
     2026-12-18: **MSFS ignores case** in a variable, a unit and an `L:` name, **not spaces**: a double space is
     refused; the `L:` prefix wants its capital). Its line says in gray "{add-on} has its own input for this: Gear
     handle", with the bin.
   - **"Swap for {add-on}'s input"** beside the bin: in every profile on this PC, everything using the user's name
     moves to the add-on's (stacks, conditions, the cycle's rows, game states, LED conditions), then the user's name
     goes. One Ctrl+Z undoes it all.
   - **Words follow by their number** (the user's "Down" at 2 to the add-on's value at 2, whatever its word); a word
     with no match: **the swap goes on and says so**, naming what couldn't follow; those show
     missing, orange, and the user edits them to fix.
   - **The add-on's input already has a stack** in a profile: **the swap asks**, as a paste would ("Copy and
     paste a whole stack").
   - Built with the catalogue (no clash before the add-on ships its own inputs).
8. **The form, as sketched** ([typed-name-form.html](gui/typed-name-form.html), validated): **Cancel and Add** (Save when editing), not applied while typing (a half-typed name
   would be asked of the game at each key); **the name checked before Add** while On ("Now: 2", "MSFS doesn't know this
   name" in orange, "Checked when MSFS runs" while Off); **"Reads as" picked** (A number, the default; Values; A range),
   not guessed from the fields; **a new value row takes the game's reading now** while On (move the lever, Add row, type
   its word); **a renamed name or word follows in every profile on this PC**, as a renamed zone (a word removed leaves
   its stacks orange). **A rename onto a name a profile carries its own copy of** (a shared profile, this PC lacking it) **is refused
   for now**, naming the profile: merging two inputs is the swap's (point 7). In the list, "Your names" under the add-on's own, a name with values a heading with its words
   under it.
   **Three calls from the review**:
   - **No live state on the lines**, the sketch's "lit" and "62 %" aside: the rule stands (a game input's line
     shows only a number's value, "232 kt").
   - **"Your names" apart and A to Z**: the add-on's own A to Z, then the user's names A to Z under their divider (not
     in the order added); a state's words in their own order under it. The pickers ("+ Condition") stay one A to Z list.
   - **The form's words are the add-on's**: its example name and its unit hint come from its `addon.toml`, with neutral
     words when it says none ("the game's name for it"); nothing MSFS's in SideStick (we don't know what Star Citizen's
     or DCS's will look like). The fields' names are settled with the form's GUI.
   - **Keys**: the first Escape puts the field's text back (as `name_field`),
     a second is Cancel; Enter is Add when Add can go.
   - **"Reads as" is a segmented choice**, a new piece, in the style guide.

**The engine, as built**
(`crates/core/src/game/typed.rs`):

- **A name's identity is the name as typed**, trimmed and its spaces single, its case kept: what the profile names
  (`state = "L:XMLVAR_Gear_Lever", is = "Up"`). Never one of the add-on's own keys (refused as taken).
- **The add-on only reads numbers**: SideStick turns each reading into its kind, so editing values or a range never
  touches the add-on. A typed value matches a reading within a millionth (of the value, above 1); a reading between two (the lever moving)
  is none of them (every word off). A range is a value with bounds (-1 … 1 inside, 0 to 100 % shown).
- **The wire**, additive to version 1: SideStick writes `watch typed-3 <name>|<unit>` and `forget typed-3` on the
  add-on's stdin (keys of its own, never reused, an add-on can't declare one), at each start of the add-on and live;
  the add-on answers `set typed-3 <number>` or `unknown typed-3`. A change of values or range only sends nothing; a
  change of unit forgets and asks again. Kept through `hello` and `closed`, their readings and "unknown" cleared.
- **`addon.toml` format 3**: `typed_names = true`. Its names numbered after the add-on's own (one numbering).
- **Kept**: this PC's in `bindings.toml` (`[[addon.typed]]` under its `[[addon]]`, tolerant of newer fields like the
  rest of `[[addon]]`); a profile carries the ones it reads in a top-level `[[typed]]` with `game = "msfs"` (not under
  `[[game]]`: a profile can read a game without listing it there).
- **A rename or an edit** (`GameInputs::rename_typed`, `Home::rename_typed`):
  `bindings.toml` first (the form's own refusals), then each profile reading the name, on copies: its inputs take the
  new name and words in place, keeping their numbers, so stacks, conditions, zones and game states follow with no walk;
  words by row (the form passes old word, new word; the swap will pass them by number). A word removed that the profile
  reads stays (orange); one it doesn't read is dropped. One clash refuses it all, nothing written. **A rename onto a name a profile carries as its own copy is refused, naming
  the profile, whether or not that profile reads the old name** (else
  this PC's definition silently wins there), and **onto a name a parked stack already reads** (never two inputs made one). One Ctrl+Z on home
  puts back every profile and, in `bindings.toml`, what the rename changed (the LED group delete's step, G19: a
  calibration made since stays). While On the add-on forgets the old name
  and watches the new one: **a held input lets go for a moment**, until the game answers for the new name.
  **Parked stacks follow too** (EDGE_CASES P20), in the same Ctrl+Z.
- **The form's engine**: **its name tried before it's saved** (`GameLink::try_name`,
  `Addons::try_name`): a key of its own on the wire as it is (`watch`, then `forget` on a new name or when the form closes),
  apart from the watches (never fed, never orange, never counted), asked again by a new run of the add-on; the form reads
  "Checking…", the reading or unknown (`TrialNow`), "Checked when {game} runs" when the add-on isn't running. The add-on's
  supervisor writes it at its next look (100 ms), never the run loop; a name the wire can't carry is never asked. Both
  add-ons send a new name's value as soon as they have one (read in their code; MSFS's first value comes from SimConnect's
  "changed" request, as for its own variables: to confirm on MSFS). **The form's words** in `addon.toml`
  **format 4**, `[typed_form]` (with `typed_names` only): `example`, `unit_hint`, `unchecked` (the names it can't check by
  their start, MSFS's `L:`), `unchecked_hint`, `same_reading`; English for now. The fake gets `Z:` names it can't check
  (they read 0), to try the hint. **"Read by"** (`Home::typed_read_by`): the profiles reading a name, A to Z.
- **The form's GUI** (`sidestick_gui::typed_form` pure and tested, `typed_form_ui`
  drawn): the form's state, the name it makes (the engine's `problems()` and the form's own two: Values with no row, a
  field that isn't a number), every refusal's words, Enter and the pause before the name is asked (0.6 s, or the field
  left) in the pure module. **The name tried**: a command down to the controller, a slot per add-on on the engine's side
  (the latest wins, cleared at Off), taken by the run loop for `Addons::try_name`; the answer comes back on the live
  views' tick in `GameNow` (with the names the game doesn't know), so nothing is added to the engine's step and nothing
  runs while the device view isn't in front. The form shows an answer only for the name its field still says, asks again
  after a Switch on, and forgets it on every way out (Cancel, Escape, Add done, the view leaving the add-on). **Add and
  Save** go through the controller (`Home::add_typed`, `Home::rename_typed`) and come back by their ask number, the form
  staying open with the refusal; "Add it" refused opens the form on it. **The bin** asks first when a profile reads the
  name. **Add, "Add it" and the bins are on home's Ctrl+Z**, one step
  each as the rename's (`Home::typed_step`): `bindings.toml` before and after, on the selected profile.
  "Reads as" is a segmented choice (`theme::segmented`, style.html).
- **Agreed** (every
  profile needs local tweaks anyway; the rest a per-add-on quirk to adjust along the way): **this PC's definition wins**
  over a profile's copy of the same name, and the next save carries this PC's (a word the profile reads that this PC's
  lacks shows missing, orange); two spellings of a name are two names ("gear handle position" isn't "GEAR HANDLE
  POSITION"); a word is 1 to 32 characters, never twice (case aside); at most 64 names per add-on and 64 values per
  name; a plain number's zones let go at once (margin 0). A profile's copy never takes one of the add-on's own names.
  A `[[addon.typed]]` table that can't be read (typed by hand, a later build's looser limits) is skipped and said in
  the session log, the rest of `bindings.toml` kept. **Its text is kept through SideStick's saves**:
  never dropped by us, the user removes it (point 7). A profile carrying `[[typed]]` is refused by builds before 11.

## The add-on's catalogue: every variable by name, ours in our words

The layer after "Type a name", which isn't enough alone. Facts it stands on: the SDK's docs list about a thousand simulation variables by category (more with the
numbered ones, per engine or per light), each with a name, a unit and Microsoft's description; SimConnect itself gives
no list.

1. **One list, by SimConnect name**.
   The add-on's own inputs keep their names in our words (`addon.toml`).
   - **Every variable by its SimConnect name**, with its unit and category, **generated by a script** from the
     SDK's docs and shipped inside the add-on. Names, units and categories are facts; **we write no description of
     our own for these** (thousands of variables aren't ours to keep).
2. **Microsoft's descriptions are never copied**, credit or not: the SDK's licence (its EULA) gives no right to reuse
   its doc pages, and what we ship is GPL. **We link to them instead**: an ⓘ beside a category (and a suggestion)
   opens the SDK's page. Names and units we show ourselves.
3. **One control, a field with suggestions**: **empty, it lists the categories** to browse;
   **typed, it searches**, a match anywhere in the name ("gear" finds "IS GEAR RETRACTABLE"), each suggestion with
   its category and unit, best first (the name itself, then a name starting with it, a word of it, anywhere). Picking
   one fills its unit (Advanced opened on it) and, for a yes/no only, its two values (No at 0, Yes at 1; any other
   kind's values are Microsoft's words: The review, point 2), never over the user's own rows or an edited name's
   kind. A numbered variable shows as "GENERAL ENG RPM:n"; picked, it fills `:1` with a hint to change the number. **A name not in the list is still taken** (an "L:" variable, a newer sim's): orange only when the game
   refuses it, never for missing from our list.
4. **It is "Type a name"'s form**, not a second one: the catalogue only feeds its name field. The engine is "Type a
   name"'s (the add-on asks the game only for what profiles use).
5. **The same control everywhere**: output to the game (IDEAS.md "Game readers: the
   shape", point 8) and any add-on with a list of its own use it. Game-agnostic: the add-on ships its list, SideStick
   draws it.
6. **What the game does with it is the game's**: a variable named differently on some aircraft ("batteries on") is
   sent or read as the user set it; we don't check it per aircraft.
7. **Boutique aircraft are not supported**: their own variables go through "Type a
   name", and a list of them is their maker's to provide.
8. **Performance**: searching a couple of thousand names while typing is instant, and only while the field is open;
   nothing on the hot path.
9. **One list, each entry tagged**: **in, out or both** (MSFS's variables are read,
   some also set: in and out; its events are only sent: out; Star Citizen's the same, telemetry in, SDK actions out,
   with the maker's marks of "Output to the game" point 3) and **its sim** (2020, 2024 or both). One entry for a
   settable variable, never two copies that drift. The field filters where it opens: an input's shows what reads, an
   output's what sends (a button commands, an axis values); the running sim's entries, or the profile's with no sim
   running; a name from the other sim typed by hand is taken as any (point 3: orange only when the game refuses it).
10. **Commands by their SimConnect name**,
   **after the reading side**, the engine's own route: reading first, then a
   command typed by hand (output point 11), then the catalogue's commands. **MSFS's own "Essentials" filter** (its controls menu: Essentials or All) is a flag the sim
   keeps per action, looked for in the sim's install folder: the menu's
   script (`fs-base-ui`, `KeyControlsComponents.js`) filters on a **tag `main`** each action carries, and those tags
   come from the sim's engine with the bindings, in no text file of the install folder. So the script can't read it
   there and the catalogue has no such tag.
11. **The script**: run by hand once per sim update; it reads the SDK's docs (the installed
   copy if the SDK has one, else the pages: 2024's are also served as markdown, `…/index.md`) and keeps only facts
   (name, unit, category, in/out, settable, sim; events marked unused dropped); its result committed in the add-on,
   nothing read at run time. Seen for ideas: MSFS-DocImport (Maxim Paperno's MSFS-Tools), its licence checked before
   anything is borrowed.
12. **Idea, not planned: the commands' in-game names read from the user's own sim**.
   Variables have no in-game name (the sim's state, in no menu); commands do (the Controls menu's "Toggle landing
   gear" for `GEAR_TOGGLE`), likely in the sim's translation files, not in the SDK's docs. Those names are
   Microsoft's words too: never shipped, in the repo or `catalogue.toml`. The idea: the add-on reads them at run time
   from the user's own install (nothing of Microsoft's distributed), so the out entries show the sim's own name in
   the user's language. **To check first**: whether the
   link from command to name is in a file at all (the Essentials tag of point 10 is only in the engine) and whether
   the SDK's licence lets an add-on read the sim's files that way.
   **The lead, to test**: not in `SimConnect.dll` (a client library, it
   sends the name as text); in the sim's translation packs, the `.locPak` files (JSON) of the `fs-base` package, keyed
   (from memory, unchecked) by the event's name, like `INPUT.KEY_GEAR_TOGGLE`, with a longer description beside it.
   Note: the packages can sit apart from `FlightSimulator.exe` (a custom packages folder), so not always beside the
   DLL. **Decided: if it works, nothing stands in the way**: read at run time from the user's own sim (as the DLL already
   is), never shipped, and every language the sim has for free.
   **The first check** (on MSFS 2020 from Steam; nothing copied out of the sim's files):
   - **The link is in a file.** The sim's `UserCfg.opt` says where its packages are (`InstalledPackagesPath`; the
     add-on could read it the same way, or find the sim from the SimConnect DLL's path). `Official\Steam\fs-base` holds
     a `<language>.locPak` per language (17, French included), plain JSON: `"INPUT.KEY_<id>"` is the Controls menu's
     name ("TOGGLE LANDING GEAR") and `"INPUT.KEY_<id>_DESC"` its line of help.
   - **The `<id>` is the sim's internal name, mostly the SimConnect event's.** Of **our twelve commands, 10 match
     `KEY_` + the event**, as do the throttle's and the elevator's axis events, with and without `AXIS_` (the
     ailerons' and the rudder's weren't tried). Two don't: `GEAR_TOGGLE` is `KEY_GEARS_TOGGLE`, `PARKING_BRAKES` is
     `KEY_PARKING_BRAKE`. So: `KEY_` + the event first, then a short list of exceptions of ours (names only, facts). An
     event found neither way keeps our own words. How many exceptions the whole catalogue has: to count when its
     commands are built.
   - **Not checked**: MSFS 2024; where an add-on aircraft's own controls get their names.
   - **So the lead works**: nothing of Microsoft's shipped, read at run
     time from the user's own install.
   - **Decided**, built with the catalogue's commands:
     1. **The case changed as well as we can**: the sim writes its names in capitals ("TOGGLE LANDING GEAR"), shown
        with a capital first ("Toggle landing gear"). **An exceptions file per add-on** (names only, facts) covers
        what the rule gets wrong: the events whose key isn't `KEY_` + the event (`GEAR_TOGGLE` → `KEY_GEARS_TOGGLE`),
        and the words kept in capitals (ILS, VOR, NAV1…).
     2. **The language**: SideStick's if the sim has it, else English.
        Never the sim's own language setting.
     3. **Commands only**: variables have no in-game name and keep their SimConnect name.
     4. **MSFS 2024 first checked by a small probe sent to a tester**. It finds
        2024's `UserCfg.opt` in its usual places only (Steam's and the Microsoft Store's, unconfirmed: to list when
        built), never a disk search, then the packages folder it names, and **reports only facts**: the paths found,
        whether `fs-base`'s `.locPak` files are there (or packed some other way), the languages, and for our events how
        many keys match `KEY_` + the event, the misses by event name. **No text of Microsoft's in its report** (no
        name, no help line), so a tester can send it as is. Likely a flag of the add-on's probe
        (`msfs-telemetry.exe --probe`). Until it's checked, 2024 shows the SimConnect names.
   - **The review of the decision**:
     1. **Who reads the names and when.** The GUI shows commands while Off, with the sim closed and no add-on running
        (add-ons run only while On). SideStick stays game-agnostic, so the app shouldn't read the sim's files itself.
        Proposal: **the add-on gets a names mode** (`--names <language>`), run by the app when it needs them (the
        add-on's page opened, the language changed): it finds the packages folder, prints `key → name` for its
        commands on stdout and ends. Kept in memory only, never written to disk. The sim not found: nothing printed,
        our words stay.
     2. **Typed commands** try `KEY_` + the name too (the exceptions file doesn't know them), so a command of the user's
        shows the sim's name as well. **The field searches both names** (a pilot knows "Toggle landing gear", not
        `GEAR_TOGGLE`); the line shows the sim's name with the event's beside it, faint.
     3. **The probe for a tester**: double-clicked with no sim running, so it never needs SimConnect. **"Not on disk"
        is an answer it reports** (no `UserCfg.opt` found, no `fs-base`, no `.locPak`), never an error. Its report holds
        paths: **the Windows user name in them is replaced** (`C:\Users\…\AppData\…`) before it's sent. It waits for a
        key before closing (a double-click's window would vanish: as our zip's own test).
     4. **The case rule** needs the sim's words only, so "Set gear" from `SET GEAR` loses nothing. The exceptions file
        lists capitals as whole words (ILS, VOR, NAV1, COM2, AP), checked against the names' words by a test of the
        file, not of Microsoft's text.
   - **The answers**: **all four agreed**. Two additions: (1) the names are Microsoft's text, so **never in a log, the session
     log, a report or a crash's files**, in memory only, as point 1 says; the names mode runs again when the add-on is
     updated, and SideStick's language maps to the sim's file by a short table of ours (`fr` → `fr-FR`), English when
     the table has no line. (3) the probe's report lists the `.locPak` files by name only (a language code is a
     fact). **Green to build** with the catalogue's commands, the probe first.
   - **The probe built**: `msfs-names-probe.exe`, an exe of its own in the add-on's crate
     (double-clicked, no arguments; never in the tester zip, `tools/release.ps1` copies by name), its finding and
     counting in `src/names.rs` in the add-on's repo for the names mode to reuse. It tries the four usual `UserCfg.opt` places
     (2020 and 2024, Steam and the Store; 2024's from the sim's developer forum) and lists the folders named like the
     sim's, one level; looks for `fs-base` under each of `Official`'s folders (never `Steam` by name, never `Community`),
     else lists two levels under `Official`; a drive's root never walked. For the English file: its size, its first
     bytes, then the 1,838 events matched against `INPUT.KEY_` keys, commands and values apart, the misses by name; keys
     only, a value passed over; no `INPUT.KEY_` key: the keys counted by prefix. The user name out of every path, the
     report printed and written beside the exe. **On one PC's 2020** (Steam): **1,689 of the 1,838 match** (1,296
     commands of 1,402, 393 values of 436); of the 149 others, **6 are a plural away** (`GEAR_TOGGLE`, `PARKING_BRAKES`,
     the brakes' and ailerons' sides) and 143 have no `KEY_` name at all (likely not in the Controls menu:
     `AP_AVIONICS_MANAGED_…`, the `…_SLOT_INDEX_SET` ones), so the exceptions file stays small and those 143 show
     their SDK name.
   - **MSFS 2024 checked** (2026-12-22, the probe on another PC with both sims from Steam):
     1. **2024 has no `fs-base` folder where 2020 keeps its names.** Its packages folder holds `Community`,
        `Community2024`, `Official2020`, `Official2024` and `StreamedPackages`; each `Official…` holds a `Steam` folder
        with no folder the probe could see in it. So 2024's names can't be read the way 2020's are.
     2. **What the probe didn't look at**: the files directly in those `Steam` folders, anything in `StreamedPackages`,
        and folders that are links (it skips them). "Not found where 2020 has them", not proof they're nowhere.
     3. **2020 gives the same counts there** as on the first PC (1,296 of 1,402 commands, 393 of 436 values, 18
        languages): the rule `KEY_` + the event holds from one install to another.
     4. **2024 shows the SimConnect names**, as decided above (point 4). A PC with both sims could show 2020's names for
        2024 too. **The names mode is parked**:
        the SimConnect names are easy enough to read in the catalogue. Back if testers say otherwise.
   - **The categories too?** (could our command list be built from the sim's files,
     the SDK mapped onto it?). **The check** (MSFS 2020, Steam; read only, nothing copied out): the
     `.locPak` files also name **the Controls menu's categories**, about 70 keys (`INPUT.CAT_…`: 15 top ones, 35
     second-level ones, 22 more), in every language (French included). But **no file of `fs-base` says which command
     sits in which category** (its other files searched for a category key: none): that link is in the engine, like the
     Essentials tag. **The answer, the SDK stays the base**: SimConnect takes the SDK's event names (our keys
     anyway), the sim's `INPUT` lines (about 4,900) hold many that aren't commands (cameras, dev mode, menus) and it
     has no unit, no "settable" and no variables. **What it could give** (an idea): the sim's own
     category names over the SDK's, in the user's language, read by the names mode as the commands' names are, with
     **a small file of ours, facts only** (an event's name → a category key), since the sim doesn't say what goes
     where. Open: whether the menu's grouping is worth that file's upkeep, and how many of the 1,838 events it would
     have to place.

**The file's reading**: the app reads
`catalogue.toml` **leniently** (a field it doesn't know is passed over), so an older build keeps its suggestions after
an add-on update adds fields (the out entries, a page per sim); **fields are added within format 1**, a format bump only
for a shape an older build would misread (then it reads nothing, as for `addon.toml`). The shipped file's test reads it
**strictly** (`parse_strict`: any other field refuses it, a `description` above all: the licence's guard, run on every
PR). The script stops on a page with no rows, fewer than 1,000 in all or none settable (the docs' markup changed). A
number after a colon searches the numbered names only, as `find` takes them.

**As built, the out entries' core** (points 9 to 11): the script also reads the SDK's
11 event pages (2020's `Event_IDs`): **1,838 events** by their SimConnect name, the page's title as their category
("Engine", "Aircraft Misc."), in a `[[command_category]]` of their own after the variables (`sends = [{ name = … }]`,
`command_docs` their pages' base), so a build reading only `reads` passes over them whole. **A name, and `value = true`
for the 436 that take a value**: **the event's
name decides**, `AXIS_…` or `…_SET`, three autobrake positions (`AUTOBRAKE_HI_SET`) excepted. The docs' parameter column
can't (it says "N/A" on `AXIS_PROPELLER_SET`, a breaker's toggle has words in it). **Left out**: the 57 the docs mark
unused (the `deprecated` mark after a name, a table under the "deprecated" heading, a description **starting** "Not
(currently) used in the simulation", "No longer used" or "Deprecated": read for that only; the docs also append "Not
currently used" to real ones, the condition levers, kept), the fuel selector's codes table (values, not events), a range
written short (`DEBUG_A - Z`); one listed on two pages kept once (`AXIS_STEERING_SET`). It stops on a row with no name,
a name not as expected, a page with none or fewer than 1,500 in all. In the core, **each category has its side**
(`Side::Reads`, `Side::Sends`; `Side::Values` for the events taking a value, offered nowhere until value commands): the
search, `find` and the browsing take one, so an input's field never lists a command, nor a button's a variable or a
value; the search reads an underscore as a space ("gear tog" finds `GEAR_TOGGLE`, "toggle" is a word
of it). The shipped file's test: every command one a typed command takes as it is, every event the add-on sends itself
among them. A settable variable stays one entry of the reads (a value sent later, point 9).

### The catalogue's review

Sound, buildable; the 2020 pages checked (each category's page has one table: name, description, units, settable; the
index links every variable by anchor). What the plan leaves open:

1. **"Out" entries need a command by name, not built**: a game command today is a key of the add-on's `[[command]]` list
   (`command.rs`), nothing sends an event the list doesn't have; "Type a name…" in the output menu (output point 1) and
   a typed command's mark (output point 11) aren't built either. **Decided**: the reading side
   first, then a command typed by hand, then the catalogue's commands (point 10).
2. **The docs' units aren't SimConnect's**: "Position (0 to 32K) 0 = off 32K = full", "Pounds per square foot ( psf )".
   The script maps them to the unit the sim takes (`position 32k`, `psf`), a table of its own, an unknown one stopping
   it. **What a pick can fill**: the name, the unit, and the kind only for a bool (yes/no at 0 and 1); an enum's values
   are in Microsoft's descriptions (off limits, point 2), so it stays a plain number, the user's words.
3. **2024's pages**: not found at the guessed addresses; the script takes them from 2024's own index. Until then, 2020's
   entries tagged 2020, the tag there for 2024's.
4. **The add-on's own inputs need their variable in `addon.toml`** (today only `list.rs` has it): for "Type a name"
   point 7 (the same variable under two inputs). **Picking an entry that is already the add-on's input** adds nothing:
   the field says it's in the list. **Not built yet**: it needs that field, so it comes with
   point 6's PR; until then the list offers `GEAR HANDLE POSITION` as any other name.
5. **One kind of category in the list**: the SDK's page titles only
   ("Brake and landing gear"), in English (SimConnect's names aren't translated).
6. **Point 7 of "Type a name" (the swap)** is a feature of its own (every profile rewritten, one undo): its own PR after
   the field, not in the first.
7. **The files**: the list in a file of its own beside `addon.toml`, `catalogue.toml` (an older
   build ignores it; `addon.toml` stays readable by hand); the script in PowerShell (no Python needed, no new crate
   for `cargo deny`), `tools/catalogue.ps1` in the add-on's repo; each entry keeps its page and anchor per sim for the ⓘ. No page of
   Microsoft's in the repo, fixtures included (handmade ones), and a test that no entry carries a description.
8. **Performance**: nothing on the hot path; about 3,000 entries (a few hundred KB) read once when the field first opens,
   a search through them well under a millisecond per key.

### The controls catalogue: the draft

Tried, the catalogue's commands showed that **the whole catalogue doesn't work for a user**.
What was built there (the SDK's 1,838 events searched inside "+ Add › MSFS › Type a name…", a pick landing loose under
"Your names") is set aside; **the reading side stays as it is** (its form, its list, its categories), but **"Your names" becomes "Your readings"** on the add-on's page.

**The draft**:
1. **"Controls"**: the generic name for what SideStick sends to an add-on directly (the sim's own word, its Controls
   menu), buttons' and axes' alike. A button's are commands, an axis's values (the catalogue's `value` mark).
2. **What the user asks is "what do I put on a button? on an axis?"**: the menus show only what fits (a button never an
   axis's value).
3. **The catalogue is a window (or overlay) of its own**, "Manage catalogue…" where "Type a name…" is today, in "+ Add ›
   MSFS", **a macro step's list and a cycle row's** too (a shortcut if something is missing in the middle of a complex
   macro).
4. **The user's own list**: "+ Add › MSFS" lists only the controls in the user's catalogue, never the SDK's whole list.
   The way to a new one: Manage catalogue… › add new › find it in the SDK's list, or type a name (a custom aircraft's) ›
   **several in a row** › close › pick it from the sorted menu.
5. **Categories**: the catalogue shows the categories as the menu does ("Gear", "Flaps", "Brakes", "Lights", "Autopilot",
   "Trim"), as collapsible lists. **A new control files itself** (`AUTOBRAKE_LO_SET` into Brakes, a flaps axis into Flight
   control): **by a rule on its name** (`…BRAKE…` Brakes, `…FLAPS…` Flaps, `AP_…` Autopilot, `…LIGHT…` Lights; the rest
   under the SDK's page: Proposal 1), **the user free to move it** (proposal 3): **their own categories**, controls
   dragged between them.
6. **Per PC, not per profile** (as the readings; the profile keeps copies of what it uses).
7. **Each control's settings live in the catalogue**: a command's mark (one-shot, holdable, while held), an axis value's
   range (value commands' own planning pass: the two to plan together).
8. **Edit and remove in the catalogue**, as the readings: rename (a typo), the bin (asking first, listing what uses it).
9. **Names**: the sim's in-game names (idea 12, point 12 above) when we get them; **else the SDK's names**. **No label of
   the user's for now** (a label only if the in-game names can't be had).
10. **The add-on's twelve commands become a demo** of the catalogue (in it from the start, named like any other: the
   in-game name, else the SDK's, no longer "Toggle the landing gear" in our words).

**Open then**: the rule of point 5 (how many of the 1,402 commands and 436 values fall through to
the SDK's pages: to count before deciding); a category's fate when emptied or renamed, and a control moved by hand that
an update's rule would file elsewhere (the user's place wins?); what "rename" changes (the event sent, so every button
follows, as a reading's); the twelve as a demo against the profiles that use them today (`gear_toggle` and the rest:
kept working, moved to the catalogue's form); where the window sits in the style guide (an overlay floating over the view, as the curve
editor); value commands' range and "Hold at / Set to" in the same window; MSFS 2024.

**The planning pass** (the open questions above):
1. **A new control files itself by a small rule on its name**, the rest under the SDK's page ("Radio Navigation",
   "Fuel System": a decent category already). Counted: ten words (BRAKE, FLAPS, GEAR, AP_, LIGHT, TRIM, SPOILER, the
   engine's, the radios', the view's) place about half of the 1,838; that's enough, **a user's catalogue holds tens of
   controls, up to about 150** (one PAP-3 alone drives many), not the SDK's whole list.
2. **The user always wins**: the rule files a control only when it's added; one moved by hand stays where it is,
   through updates too. An emptied category stays until binned; renaming a category changes its label only.
3. **Rename only for a name typed by hand** (a custom aircraft's, a typo), every button using it following, as a
   reading's. A control picked from the SDK's list has none: its name is the event sent.
4. **The twelve as a demo**: today's profiles (`gear_toggle` and the rest) keep working, the add-on mapping each old key
   to its event, shown under the event's name. **"Brakes" stays the add-on's own** (both brake axes, not an SDK event),
   named "Brakes", the first value command.
5. **The window floats over the view**, as the curve editor; a command's mark and an axis value's range (with "Hold at",
   "Set to" and "Step") live in it, so **value commands are planned in the same pass**.
6. **Idea 12 after the window**, the probe for a tester
   first.
7. **The categories in our own words** (on [the check](#the-add-ons-catalogue-every-variable-by-name-ours-in-our-words),
   idea 12 "The categories too?"): the starting ones (about 20: the rule's and the SDK's pages) in our translation
   files like any UI text; **no file placing events in the sim's menu**. Only the commands' names come from the sim;
   the user's own categories are their text.
**Still open, for the next pass** (with value commands): the window's sketch (style guide: which piece), the file's
shape in `bindings.toml` and the profile's copies, several added in a row, the bin's list of users, MSFS 2024.

**What stays from the first version**: its data (commands and values apart, the search, the script) is what the
window stands on; its GUI (the search in "+ Add", a step's and the editor's "Type a name…", a pick of one's own
landing again) is parked as a draft, its pieces reused where they fit.

**The review of the planning pass** (counted on `catalogue.toml`'s 1,838
events). Sound and buildable once the next pass is done; what the plan should still say:
1. **The rule, counted: "about half" holds, but only matched by whole parts of the name.** Matched as plain text, LIGHT
   files ten FLIGHT events in Lights (`TOGGLE_FLIGHT_DIRECTOR`, `FLIGHT_LEVEL_CHANGE`, the flight plan buttons,
   `FLIGHT_MAP`) and COM files `ADF_COMPLETE_SET` and the compass's in the radios. Proposal: a word
   matches a whole part between underscores, a number after it allowed (`COM1`, `THROTTLE2`), a plural too, plus a few
   compounds listed (`AUTOBRAKE`). So: **673 of the 1,402 commands, 262 of the 436 values**
   placed (51%).
2. **Fourteen names match two words**: the nav lights (`NAV_LIGHTS_ON`: Lights or the radios' NAV), the autopilot's
   nav hold (`AP_NAV1_HOLD`), the helicopter's beep trim (`HELICOPTER_ENGINE_1_BEEP_TRIM_SET`). Proposal:
   the rule is an ordered list, the first match wins: Autopilot (`AP_` first), Lights, Brakes, Gear, Flaps,
   Spoilers, the engine's, Trim, the radios', View. All fourteen land right that way.
3. **The limit: 64 names of the user's per add-on, readings and commands in one list** (`MAX_TYPED`, `put_typed`),
   against a catalogue of up to about 150 controls. A reading costs a watch on the wire, a control nothing until sent.
   Proposal: the controls a list and a limit of their own (256), the readings' 64 kept. For the file's
   shape (next pass).
4. **The twelve have two identities**: a profile names `gear_toggle` (the add-on's key), the SDK list `GEAR_TOGGLE`, and
   only `list.rs` knows the link. Today a user can add `GEAR_TOGGLE` beside the demo (`has_key` doesn't check the
   commands, nor an event), so one event shows twice. So `addon.toml`'s `[[command]]` gains its `event`; adding a
   control already there says so: the same gap as [the reading side's point 4](#the-catalogues-review), to build
   once for both. An old key is read and mapped, never rewritten in the profile (an older build still reads it).
5. **Rename follows already** (`Home::rename_typed`, the editor's "Rename": every button sending it follows): planning
   point 3 needs nothing new.
6. **The categories' words belong to the add-on** (game-agnostic): the starting categories and the rule in the
   add-on's own files (its translation file, `addon.toml` or `catalogue.toml`), not in `en.toml`. **Open**:
   the readings keep the SDK's page titles in English ("Autopilot/Assistant"), the
   controls get ours ("Autopilot"), so the add-on's page shows two vocabularies side by side. Fine for now or aligned
   later?
7. **A control a profile uses that this PC's catalogue lacks** (a shared profile; `Typed.here` already marks it): "+
   Add" lists only the catalogue, so it shows only on the button's action. Proposal: marked missing there, as a
   reading is, with "Add to my catalogue". For the next pass, with the profile's copies. (Since: it works at once, not
   marked missing.)
8. **The style guide**: the window floats as the curve editor (a piece). Two pieces aren't in it
   yet: **collapsible lists** (a category's) and **a drag between lists** (the steps list drags within one list only).
   Proposal: a category a header row with ▸/▾, a control dragged onto another category's header plus a right click
   "Move to ›" for the same (egui's drag between nested lists is fiddly, the menu always works). For the sketch.
9. **Opened from a macro step or a cycle row** (planning point 3): a floating window over a floating editor. The
   sketch should say whether the catalogue replaces the editor for a while or sits over it; also that a control added
   there lands in the step's list at once. (Since: picked from the menu.)
10. **Against the other ideas**: nothing ruled out. The window and the rule should be the add-on's (an SC add-on
    has its own actions by name, its own categories); the Loupedeck's screen action shows an input's value, not a
    control, so it's untouched.
11. **Performance**: (1) nothing on the update; (2) no thread or wait on the hot path: the names mode is a process run
    while the add-on's page opens (one `.locPak` read, then it ends), the catalogue read with `bindings.toml`; (3) the
    budget unchanged.
12. **Buildable now, apart from the window**: Q12's mode change (decided) and the probe for a tester (idea
    12, point 4). The window waits for the next pass (value commands, the sketch).

**The first answers**:
- **Points 1 and 2, the rule**: whether to go back to the SDK's pages only. The case for keeping
  the rule (whole parts, the ordered list): the pages alone are too coarse for a menu ("Engine" holds 431 events,
  "Radio Navigation" 349; three quarters of a 150-control catalogue would sit in those two). **To settle in the pass.**
- **Point 3, the limit** (a user can't be told to map anything, but only 64): **no limit a user
  can reach.** The proposal: the 64 is only a guard against a broken file, nothing on the hot path needs it; the
  controls' guard well past anyone's list (a few thousand, more than the SDK's whole list); the readings', which cost a
  watch in the sim while On, set as high once measured (500 readings on MSFS).
- **Point 4, "Brakes"**: the SDK's names for ours, but "Brakes" is our own creation. Proposal: it closes with value commands. We made it because the SDK's `BRAKES` adds a little
  pressure per send; the SDK also has `AXIS_LEFT_BRAKE_SET` and `AXIS_RIGHT_BRAKE_SET`, so "both brakes full while
  held" is those two on one button, each "Hold at" full. "Brakes" leaves the add-on's own list and becomes **a recipe**
  ("full brakes on a button"); profiles using `brakes` keep working, mapped to the two events; **the catalogue then
  holds the SDK's names only, no exception.** The trims stay as they are: the SDK's `ELEV_TRIM_UP` with "while held"
  (the draft's point 7).
- **Point 5, rename**: fine.
- **Point 8, the style guide** (collapsible lists, a drag between lists, "Move to ›"): **left open**,
  for the sketch.

**The final answers**:
- **Points 1 and 2: the rule** (over the SDK's pages alone): whole parts of the name, the ordered list above, the
  rest under the SDK's page.
- **Point 3**: agreed, no limit a user can reach; the guards only against a broken file.
- **Point 4**: agreed, `event` in `[[command]]` and "already there" checked once for readings and controls. **"Brakes" as
  a recipe** agreed (the two `AXIS_*_BRAKE_SET` on one button, each "Hold at" full; the pedals' axes giving way while
  it's held, value commands' call 2). The old key: **the add-on keeps `brakes` as a hidden key** (accepted on the wire,
  never listed), so old profiles work with no rewrite and no translation in the engine. **For value commands' pass**:
  every value needs its range, and the SDK's parameter column is unreliable; the `AXIS_…` ones take -16383 to 16383
  (a fact), the `…_SET` ones vary (a flaps index, an altitude in feet): where their range comes from is the pass's
  first question.
- **Point 6**: agreed, the categories' words are the add-on's (in its own files, translated there). **Two vocabularies
  fine for now** (a control is found through our own catalogue anyway).
- **Points 7, 9**: agreed; for the sketch, the catalogue sits over the editor that opened it (a control added there
  is then picked from the step's menu).
- **Point 12**: agreed, **green to build now**: Q12's mode change and the probe for a tester. The window
  waits for the next pass (value commands, the sketch).

**The window's pass** (the sketch: [docs/gui/controls-catalogue.html](gui/controls-catalogue.html),
validated). The window without the value settings, so it doesn't wait for the measuring probe ("Data before design"): their
place is left empty.
1. **A list of controls by category**, never empty at first (our starting few). In "+ Add › MSFS": **the categories, each
   opening its controls** (less to scroll), then "Manage catalogue…". A category with
   nothing for this input (a button, an axis) is left out.
2. **On top**: "Select multiple" and "New category" on the left, "Add a control…" on the right,
   beside the list it opens (swapped with "Select multiple").
3. **Adding several in a row**: "Add a control…" opens the add-on's list **beside** the user's and it
   stays open until closed; a click adds, the control landing in its category. One already there is ticked.
4. **What was added since the window opened is striped**, plain at the next opening. The add-ons' stripes, which
   elsewhere say "the add-on's part": kept (everything in this window is the add-on's).
5. **"Select multiple"**: boxes on the rows and the categories, then "Move to…" (a new category too) or "Remove". No drag
   in the first version (replaces the review's point 8, above).
6. **Remove asks once for the whole selection**, listing what uses them; those keep working, the profile having its own
   copy. None in use: removed at once, as a reading.
7. **The starting few are a demo, not a requirement**: one removed stays gone through updates, "Add a control…"
   brings it back.
8. **A category binned with controls in it**: they go back to the category the rule gives them (to "Other"
   when that's the one binned). It stays gone, a new control goes to "Other" too; "New category" with its name brings
   it back.
9. **A click on a control opens its settings** under it: how a command acts; an axis value's with value commands.
10. **Buttons' and axes' controls in one list**, each with its icon (a button, a curve).
11. **The categories in our own words stands** (the sim's names would need our words as a fallback
    anyway).
12. **An open book on the add-on's card** on home, in the stethoscope's place, left of the cog: gray as the cog,
    sky blue under the mouse, it opens the same window over home. Only on an add-on that takes controls (none on one that only reads its game, Star Citizen's).
13. **"Manage catalogue…" stays in sight** at the bottom of the categories, a long list scrolling above it.
14. **A name typed by hand, a button's or an axis's**: its name decides (`AXIS_…` or `…_SET`, as the script does), a
    switch in its settings when that's wrong (not in the sketch).

**The review of the window's pass** (read against the code, the sketch and
`style.html`). The window is buildable and the sketch holds.

*Three things to decide:*
1. **An axis control added by the user has nothing to drive it yet.** The add-on sends four axes (throttle, ailerons,
   elevator, rudder), each with its range, its direction and its rest at Off written by us. The sketch's list starts
   with two it can't send (`AXIS_FLAPS_SET`, `AXIS_SPOILER_SET`) and "Add a control…" offers all 436 values. Even the
   `AXIS_…` ones, whose range we know, lack a direction (the ailerons turned out reversed) and a rest (a mixture going
   to its middle at Off). Proposal: **the first version adds buttons' controls only (1,402); the four axes that work are
   in the list from the start, the other values come with value commands.** Point 14's switch (a typed name for a
   button or an axis) waits with them.
2. **"Held" does nothing of its own on MSFS**: its events have no stop, so the add-on sends a "Held" one once, as "Once
   per press". Today's form already offers it. Proposal: the add-on says which ways it takes, so MSFS shows two ("Once
   per press", "Repeated while held"); another game's add-on can show the three.
3. **Opened from a macro step or a cycle row, what lands in the step?** The draft (point 4) says close, then pick it
   from the menu; the final answer to points 7 and 9 says it lands at once, which doesn't say what happens when three
   are added in a row. Proposal: the draft's way everywhere, nothing lands by itself.

*The rest:*
4. **"They keep working there" (point 6) isn't true today.** A command of the user's goes out only if this PC's
   `bindings.toml` has it (`names_for`, `GameLink::command_key`); the profile's `[[typed]]` copy only feeds "Add it".
   Removed, its buttons would go dead ("not in its list"). So **the engine names to the game what the running profile
   sends, from the profile's copies**, this PC's mark winning when it has one (K14). Two gains: a shared profile's
   controls work at once (no orange for them; "Add to my catalogue" stays, as a convenience), and a catalogue of 150
   costs the game nothing, only the profile's own are named to it.
5. **One event, one control.** A demo has a key (`gear_toggle`), the SDK's list an event (`GEAR_TOGGLE`).
   `[[command]]` and `[[axis]]` gain `event` (`addon.toml` format 9), the menus show the event's name, a new pick writes
   the event's name in the profile, an old key is still read and shown under its event. If the user changes how a demo
   acts, an old key follows. Names compared case aside (`gear_toggle` typed by hand is "already there").
6. **The file**: controls stay in `[[addon.typed]]` (`sends = "event"`), their categories in `[addon.placed]` (as
   built, below); the add-on's table gains the
   user's categories (a key, a label; a rule's category keeps its key when renamed, so new controls still file there)
   and the demos removed. A demo gets a typed line only once its way of acting changed. The controls' limit
   apart from the readings' 64: a few thousand, only against a broken file.
7. **The rule is in the add-on's file** (ordered words and their category, then a category per SDK page), SideStick only
   applies it. A name typed by hand goes through it too, "Other" when nothing matches (the sketch sends them all to
   "Other"). The SDK's "Miscellaneous" page is "Other". A binned category stays gone
   (the answers below).
8. **Missing from the sketch, for a name typed by hand**: a typo's way out (rename, agreed in the planning pass) and
   "MSFS doesn't know this name". Proposal: both in the control's settings under it, the row orange when MSFS says so.
9. **The remove question names the input** ("A320 · Throttle, button 12"); today's code knows the profile only. A core
   function to write, counting macro steps, cycle rows, zones and parked stacks, by the event and its old key.
10. **Undo**: every click is saved at once, so each is a step of home's Ctrl+Z, which also brings back a control removed
    without a question. Escape or a click beside closes the window (nothing waits to be saved), a rename in progress
    first.
11. **What the window replaces**: "Your names" and "Type a name…" in the three menus, and the command form.
    "+ Add › Zone › MSFS" gets the same menu (built without "Type a name…"). The add-on's page keeps the readings only.
12. **The search**: the sketch finds words in any order ("toggle gear"), the built one needs them as written. The
    sketch's way, for both lists.
13. **The size**: both lists side by side are 880 wide, our window goes down to 720. The two share the width, 340 each
    at the least.
14. **The style guide**: no clash. New pieces to add once built: the select mode, collapsible categories, the book.
    Dropdown lists elsewhere (the action editor's Command) get the same categories.
15. **Performance**: (1) nothing on the update: how a command acts is worked out at load, as today; (2) no thread, no
    wait on the hot path: a click writes `bindings.toml` on home's side, as "+ Add…" does; (3) the budget unchanged.

**The build** (1 to 3 answered below): a core PR (4 to 7, 9, 12, with their tests), then the window's.

**Decided**:
- **1, axis controls: shown, grayed.** "Add a control…" lists the other axis values too, grayed, not addable, a hint
  saying they come later; the four axes that work are in the list from the start.
  The four axes' own names stay addable: one removed comes back through "Add a control…" as any of the starting few
  (point 7 of the pass).
- **2, "Held": hidden for MSFS**, the add-on saying which ways it takes.
- **3, from a macro step or a cycle row: nothing lands by itself**, as the draft: close, then pick it from the step's
  menu (replaces the final answer to points 7 and 9 on this).
- **"Brakes" stays listed until value commands** (hidden with the window, no new full brakes button
  could be made in between, the recipe needing "Hold at"). The one name in the list that isn't MSFS's, the one held
  control there: its settings say "held", nothing to pick. It leaves the list, for the recipe, with value commands.
- **Point 4, a shared profile's control this PC lacks: it works at once**, no orange, "Add to my catalogue" offered
  (replaces "marked missing" in the planning pass's review, point 7).
- **The SDK's names first**: the window doesn't wait for the in-game names (idea 12), which come after in the same lists
  (replaces the planning pass's point 6).

**The answers on 4 to 15** (read against the code). Agreed, with these changes,
the core PR first; two more decisions at the end.
- **Point 4: agreed, and right about the code** (`names_for` reads this PC's list only). Three things to add:
  - **Which mark wins**: this PC's, a demo's own counting as one even with no line in the file; the profile's copy only
    for a control this PC doesn't have (never added, or removed).
  - **A command is never forgotten while the add-on runs**, only added to: today a `forget` drops the name but not
    what's held under it (`translate.rs`, `held.rs`), its `stop` then finds no key (`held_verdict`: "not in its list")
    and a "while held" one stays in the add-on's list, a log line every 100 ms. Rare today (a name removed while held),
    a profile switch while one is held could then do it. SimConnect can't unmap anyway. The names of the readings are still forgotten.
  - **The commands leave the 64** on the wire too (`GameLink::sync`), not only in the file: else a profile's commands
    take the readings' places. The names go to the add-on before the new profile's first send.
- **Point 5: agreed.** `event` is optional: "Brakes" has none and keeps its key.
- **Point 6: agreed.** A category the file names but doesn't have: the control goes to its rule's, nothing lost.
- **Point 7: agreed**, the sketch's "Other" for every typed name was a shortcut. "Comes back": no, answer 1 below.
- **Point 8: agreed, but it clashes with point 4**: if only the profile's controls are named to the game, MSFS never
  says it doesn't know one just typed. So **a name typed by hand is tried when it's added and when its settings open**,
  through the form's own trial (`GameLink::try_name`, which already sends a command as a `map`). The game not
  connected: nothing said, not orange.
- **Point 9: agreed**, every profile looked at, as for a reading.
- **Point 10: agreed that each click is a step**; Ctrl+Z with the window open: answer 2 below.
- **Points 11, 12, 14 and 15: agreed.** For 12, a name with the words as typed comes before one with them in another
  order.
- **Point 13: agreed**, 340 each; a longer name (up to 50 letters: `ELECTRICAL_BUS_TO_EXTERNAL_POWER_CONNECTION_TOGGLE`)
  is cut, whole on hover.
- **A gap left by decision 1**: an axis value *typed by hand* (`…_SET`, `AXIS_…`). Added as a button's control
  it would be sent with 0, which can put a throttle or a trim to 0. So it's refused with the same "later" hint as the
  grayed ones, until value commands bring point 14's switch.

*Two more decisions*:
1. **A category of ours binned, then a new control that would file there**: the control goes to "Other" and the
   category stays gone, as a removed demo does; "New category" with the same name brings it back. **It comes back with its controls**:
   those in "Other" whose names file them there, in the same Ctrl+Z.
   One in any other category stays where it is. One the user put in "Other" by hand comes too: the file doesn't say who
   put it there, not worth a field for so rare a case.
2. **Ctrl+Z with the window open**: it undoes what was done in the window, back to its opening and no further (an
   older edit of the profile behind it would change unseen); once closed, home's Ctrl+Z goes on from there.

**The core as built**. `game/controls.rs` (the rule, the
add-on's side), `bindings/controls.rs` (this PC's edits, one per click). What differs from the points above, or was left
open there:
- **Each control's category sits in a table of its own** (`[addon.placed]`, the control's event or key = its category), not as
  `category` in `[[addon.typed]]` (point 6): "Brakes" has no event, so a line there would be read as an event of that
  name, and a demo only moved keeps following the add-on's way of acting (K14). `[[addon.category]]`: `key`, `label`
  (made or renamed), `binned`; `removed`: the demos gone.
- **"Brakes" and the SDK's `BRAKES` are two controls**: one with no event is known as `key:brakes`.
- **An old key and its event are one in the engine**, worked out as the profile is prepared (`one_control`): one hold, one
  mark. The profile keeps what it says.
- **What a profile sends is named to the game by the run loop** at a switch or an edit, before that profile's first send;
  never forgotten while the add-on runs. The supervisor names the readings only.
- **An axis keeps its key in the profile** (`game_axis = "throttle"`), shown by its event: an axis by its event comes with
  value commands.
- **The rule**: the ordered words of the review, plus STROBE. The words place 676 commands and 263 values (the review's
  673 and 262 before STROBE; the test says 266, with the add-on's own ailerons, elevator and rudder, which say their
  category themselves), the SDK's pages the rest, "Miscellaneous" to "Other" (a test on the shipped files).
- **Our words for the pages** (`addon.toml`): Autopilot, Lights, Brakes, Gear, Flaps, Spoilers, Engine, Trim, Radios, View,
  Flight controls, Electrical, Fuel, Instruments, Aircraft, Helicopter.
- **A category can't take the name of one of the add-on's that isn't shown yet** when renamed: a control filing there later
  would make two of one name. "Other" is neither renamed nor binned.
- For the window: a control's way of acting changed while On reaches the engine at the profile's next load or edit, so the
  window hands the profile over.

**The window as built** (tested on the Daher). `catalogue.rs` (what it shows and
asks, tested anywhere), `catalogue_ui.rs` (drawn), `home/catalogue.rs` (each click). As the sketch, with:
- **New category** is typed first, then made (one Ctrl+Z, no "New category 2" left behind).
- **"Rename" stays beside an action editor's command** typed by hand: it opens the window on it.
- **Remove makes the profiles' copies current first**, so a way of acting picked since a profile's last save isn't lost,
  in the same Ctrl+Z.
- **How a control acts, changed while On, reaches the running profile at once.**
- The editors' command lists are the same category menus, "Manage catalogue…" at their end.
- The add-on's page keeps the readings only; the command form is gone.
- **After its review**: a name typed then a click elsewhere, both count, the name first; "Close" waits for
  the answers still due, so an editor under the window follows a rename, and stays open to say a refusal. "Add to my catalogue" goes by the control ("Brakes", not
  the SDK's `BRAKES`). The name no category can take is "Other" in the window's language. A binned category made again takes its controls back (built).

## Copy and paste a whole stack

A big QoL gap: copy an input's whole action stack and paste it on another input, mode or config. Half
designed already: DESIGN.md "Identity and names" has the IDs rule for a stack pasted from another profile (new
IDs) and for a mode copy (the same zone). An internal clipboard is enough (our egui has no system clipboard, "Copy
and paste with other apps" above). Mostly GUI. **Its use cases grow**:
"Type a name"'s swap (point 7 there) pastes a whole stack onto another input, asking when that
input has one; built once, both use it.

## An input display for streamers

Showing the devices' inputs on screen, a trendy thing among streamers. They usually want it **in the stream,
not on their own screen**: an OBS source the viewers see. So the cheapest form costs the game nothing: **a normal
window** (not over the game) that OBS captures, or later **a page OBS reads from localhost** (a listening port: its own
security check first, localhost only, the good citizen rule). Another view of the overlay's process (DESIGN.md "The
overlay's shape"), reading the same stream from `run`. Later.

## Tips while the engine spins up

Not a "tip of the day" popup at launch (it interrupts, it's read once and closed, the app often starts in the tray,
and it's needless chatter). **One quiet line under the start's waiter** (the spool-up gauge,
docs/gui/spool-up.html), while the user waits anyway: "Ctrl+Shift+A holds every axis where it is". No click, gone
when the app is ready. Taken from the tutorials' and the recipes' texts (nothing new to write, translated with
them); a different one each start; an off switch in the global options. Small: the waiter exists.

## Tips for the steps that have none

Writing the guide's walk-through ("Your first profile") showed four steps with no tip of their own in the app: the
pre-map, the modes (making one, its switch), linking a game, binding in game; the tray has only a line in the switch's
tip. There's a lot to see and do in the GUI, so they would help. To weigh with the tutorials' next pass
("Show tutorials", DESIGN.md).

## Twins with swapped cables

Two identical devices without a serial are told apart by their USB port, so swapping both cables swaps them
silently. Each unit rests at a slightly different center (the calibration and the checkup measure it), so the
checkup could say "these two look swapped". Too fragile for now; "Tell them apart" is easy
to run again instead (DESIGN.md "Identical devices").

## The mask: a sidekick for the tray and the loader

With the name "SideStick": a domino mask, the sidekick's, as the tray icon
and on the loader, in the room left of the spool-up (docs/gui/spool-up.html). **Our own mask, not Robin's** (DC's
character: their colors and anything that reads as him stay out, like the manufacturer images). Drawn
with an image tool. An idea: the mask worn by a stick's grip, so name, mask and joystick are one picture.

## Themes

Built-in themes, as SolidCraft has. Cheap to keep possible: every color already comes from the theme (`theme.rs`, DESIGN.md "Levels", no part
picks a raw color), so a theme is another palette. What can't move: the levels' meanings (red, orange, yellow,
blue, green) and each device's own color, so a theme changes the surfaces and the text, not what a color says. A
light theme would need every level checked for contrast. Its home when it comes: the cog's card.

## A few flashy colors in the palette

Not important now. The fake add-on's `color = "green"` outline is flashy and pleasant.
A few such colors among the ones a device or an add-on can pick (the cog's Color…), beside today's softer
ones.

## Encoder to axis: steps driving an axis

An axis SideStick keeps itself, moved by a knob's clicks or two buttons. **Its design is in [DESIGN.md "Encoder to
axis"](DESIGN.md#encoder-to-axis)** since it was built. What stays here: the use cases and what's parked.

1. **On a game output, two ways**: **the game's own step** (MSFS's trim up and down
   events: the simplest, a click is a step sent, "Output to the game: the planning pass", point 3; but at the sim's
   size) or **our axis sent as a value** (the trim's position: the user's own step, as fine as wanted). The case that asked for it
   is the second: MSFS's pitch trim on a physical axis is still unusable even with a soft center at 60+ %, the sim's step
   too coarse. Our axis is also what vJoy, the conditions and the zones need, where SideStick has to know the value.
2. **Use cases**: Star Citizen's trim (no binding of its own), a heading bug or a radio knob on a Virpil encoder, the
   Loupedeck's knobs ([its section](#the-loupedeck-as-an-input-device), answer 2).
3. **Parked, back on a real use case or users asking**: every device's encoders and buttons (once it's solid on the Loupedeck);
   a faster-spin curve (every click moves as far; the clicks are counted, so nothing is redone to add it); starting
   where it was last ("the last", saved between runs) or at an end (the middle only, as T6 had it); wrapping, an option offered on a value that goes round (a heading; the game's own step wraps by itself).

## The Loupedeck as an input device

Many pilots own a Loupedeck (sales ended, Logitech). **The goal**: its 12 keys, 6 knobs
and 8 round buttons used as a joystick in SideStick, mapped to vJoy like any device. **Not** the vJoy plugin that runs
inside Loupedeck's software (Game Control Plugin): a device mapped to a device, as for MSFS above. **Not** a firmware
mod either: no custom firmware exists, and flashing one could brick a device no longer sold.

**Inside SideStick, not an add-on**: it's a device in its own
right, as a PAP-3 would be: there's no add-on for Virpil either. **The rule: a device lives in SideStick, a game gets
an add-on.**

**The way** (from the community's work, to check on a real device): SideStick reads it itself. The Live, Live S,
CT and Razer's two Stream Controllers show up as a USB serial port (vendor `0x2ec2`, Razer `0x1532`), with a short
WebSocket-like handshake, then small messages: a button down or up, a knob's click left or right, a touch on the
screen (x, y). Reference: the [foxxyz/loupedeck](https://github.com/foxxyz/loupedeck) Node library (MIT); a Rust crate,
[loupedeck-driver](https://github.com/GuyOnWifi/loupedeck-rs) (GPL-3.0), young and unvetted. The Loupedeck+ and the
original don't speak it. In SideStick: a second input backend beside DirectInput, the device in the device list
like a joystick, each knob an encoder (a pulse per click, as on a Virpil). Games never see it: no HidHide.

**What it costs**: the 12 keys are a touchscreen, black until drawn, so at least a label per key (a number or the
user's name for it); Loupedeck's own software closed while SideStick holds the port (one app at a time). Built only
with a device to test on. After the core, like the Stream Deck in the list above.

**Seen on a real device** (a Loupedeck Live; read only, a PowerShell
probe, nothing sent but the handshake). The way above holds:
- **USB 2EC2:0004**, a composite device: a serial port (`MI_00`, COM3 here) and an audio-class interface (`MI_02`),
  nothing HID: not in DirectInput, so HidHide has nothing to hide.
- **Logitech's software holds the port** (LogiPluginService, Loupedeck's software since Logitech took it over):
  "access denied" until it was quit. One app at a time, as expected.
- **The handshake** (LF line ends, as in foxxyz's) answers `HTTP/1.1 101 Switching Protocols`, then a few
  `0x73` messages of its own, then frames `0x82, length, [length, command, transaction, body…]`. **A session
  ended without a WebSocket close frame** (`88 80 00 00 00 00`; a killed app, or Logitech's software quit) leaves the
  device connected: the next handshake gets no answer until a close frame is sent, then the handshake again. Every
  command we sent was answered with its transaction id, and the close frame with a close (code 1000).
- **Buttons** (command `0x00`, body `id, 0 down / 1 up`): the 8 round buttons are ids 7 to 14, left to right; each
  knob's press is ids 1 to 6 (left column top to bottom, then the right one), the same ids as its turns.
- **Knobs** (command `0x01`, body `id, signed delta`): **one message per click, delta always ±1**, even spun fast
  (17 clicks about 20 ms apart, none merged): an encoder, a pulse per click, as planned. Twice a single click seemed
  to come as two (35 ms apart): to watch when it's built.
- **Touch** (`0x4D` down and move, `0x6D` up; body `0, x (2 bytes), y (2 bytes), touch id`): one screen about 480 ×
  270 across the left strip, the 12 keys and the right strip (strips about x < 60 and x > 420), a move every 14 ms
  (about 70 a second). Keys, swipes and the strips' slides all read. **The "touch id" isn't a finger's name**: it changes while a finger rests (38, 46, 47, 50, 51, 52), two fingers may have the same. Two fingers are
  reported each on its own and a lift says exactly where that finger last was, so a finger is followed by its place ([D40](EDGE_CASES.md#device-identity)).
- **The vibration** (command `0x1B`, one byte: the pattern; answered in 2 ms, felt on the Live). The patterns
  match the numbered effects of TI's DRV2605 haptic chip where we can tell (1 to 123: clicks, buzzes, ramps, hums; foxxyz names 28 of them). **How they feel**: the
  strong ones too fast, like a phone buzzing from the other side of the room; the faint slow hums better, **123 the best** (TI's
  "smooth hum 5, 10 %"). Another library cuts a pattern short by sending a faint one after it: on the Live every buzz felt
  as long as before, so **there's no short tap to be had, and nothing we know of stops one**. **Never 118** (10 s at full strength, stopped only by
  pulling the plug). **In SideStick**: better, less annoying but still long.
  **Another way exists, not taken**: a command `0x2E` gives each key an effect with a duration, played by the device itself
  ([LoupixDeck's notes](https://github.com/RadiatorTwo/LoupixDeck/blob/master/docs/NATIVE_HAPTIC.md), on a Live S). They dropped it: on their device it ended up playing
  nothing, it waits for a held finger and turning it off freezes the motor until the cable is pulled. What Loupedeck's own software plays isn't documented.
- **How fast it draws** (on a Live, for animations one day): about 800 key pictures a second go over the port, one key
  or twelve sharing them (12 keys: 67 each). SideStick keeps to 20 a second per key, plenty for numbers; an animation could have 60. Not known: how
  often the panel itself refreshes, nor what a touch or a strip feels like under that load.
  **Looked up online**: Loupedeck published nothing on its refresh, no teardown names the panel (one shop's "120 Hz" is on a page calling it a
  32-inch screen: ignored). [LoupixDeck](https://github.com/RadiatorTwo/LoupixDeck/issues/440) measured the Razer Stream Controller, the Live's twin by its reviews: all twelve
  keys in 16.4 ms, both strips in 6.7. **It agrees with ours** (twelve keys in 15 ms): about 60 a second for the keys, 40 with the strips. Left to test for an
  animation: whether the panel shows them all and how a touch feels meanwhile.
- **The write pass**: a label drawn on a key (the frame buffer `0x10` on display `00 4D`,
  x 60 for the first key, 90 × 90, RGB565, then `0x0F` to show it), brightness (`0x09`, 0 to 10) and a round button's
  color (`0x02`, its id then RGB) all worked. **On the close frame the device clears its screen and puts its buttons
  back to its own blue**: a fail-safe for free when SideStick lets go cleanly.
- **On the test PC the Live is SideStick's only**: Logitech's software and plugin uninstalled,
  so nothing else holds the port. No firmware updates to miss: Logitech has ended the Loupedeck's support.
  **For the release notes**: a Loupedeck that Logitech dropped lives on in SideStick.
- **Unplug and replug**: the unplug ends the read at once with an I/O error (nothing hangs); plugged
  back, the same COM3 answers the next handshake at the first try. The `0x73` messages after each `101` are the
  device echoing our handshake's lines (stale bytes after them until a power cycle zeroes them): ignored.

**Decided for the planning pass**:
1. **A device like a joystick**, in the device list with the others.
2. **A knob as an axis too**, beside its clicks as button pulses. **Now a general concept**:
   ["Encoder to axis"](#encoder-to-axis-steps-driving-an-axis),
   its open points there.
3. **What a key shows** beyond a number or the user's name for it: a lot of work, so later.
4. **The strips as sliders** (better than buttons): they report the finger's height, so an axis; open: the
   value jumps to the finger, or the finger drags it from where it was.
5. **The round buttons' colors go with the LED module** (DESIGN.md "LED control"): the Live as one more LED device.
6. **The doctor's finding when another app holds the port**: consistent and useful.

**The planning pass** (built after the core):
1. **Its inputs, numbered as a joystick's**: the **8 round buttons** as buttons; each of the **6 knobs**
   a press (a button) and its turns (a pulse per click left, one per click right, as a Virpil's encoder); the **12
   touch keys** as 12 buttons, held while a finger is on the key; the **2 strips** as 2 axes. **Swipes ignored** for
   now (gestures, not controls). About 38 buttons and 2 axes: one Loupedeck fits one vJoy device.
2. **A knob or two buttons as an axis**: ["Encoder to axis"](#encoder-to-axis-steps-driving-an-axis),
   **managed on the input, like a merge** ([DESIGN.md](DESIGN.md#encoder-to-axis), point 6).
3. **The strips: the finger's position, eased**: on a touch the value **glides to the
   finger** over **150 ms** (the axis handover's time, DESIGN.md "Conditions (core)", **its own value** so a test can change it), then
   **follows it one to one** (about 70 readings a second; ease the jump, not the follow, or every slide
   lags). A softer feel is the axis action's own smoothing (O16).
4. **The keys' screens: a "Screen" action**, what the device shows on a key, **in any input's stack, as an LED action**, so **modes and conditions come for free**:
   designed in [DESIGN.md "The Screen action"](DESIGN.md#the-screen-action), its colors and the buzz with it (now one switch for the device). What
   it shows of a game is allowed (CIG's terms: "a display may update automatically in response to telemetry").
5. **The first step past the text: an icon from a file**, right after the first
   build: the screen action browses for an image, **copied into `%APPDATA%\SideStick\icons`** (a closed loop: the
   profile points at our copy, the PC's like the presets), PNG and JPG first, scaled to the key's 90 × 90 (its light, its name: point 9 of the section linked below); a profile shared
   without its icons falls back to the keys' text, never blank; we ship no icons of our own. **CIG's icons are SVG**
   (221 in StarDeck): SVG comes with them if RSI ever says yes.
   **Then the rest** (["A key's look and a game's design"](#a-keys-look-and-a-games-design)): CIG's [StarDeck](https://github.com/cig-oss/sc-stardeck-plugin) (its Stream Deck
   plugin, Rust) as **the inspiration, ideas only**: its licence (CIG's developer terms) is source-available, Star
   Citizen only, no sublicensing, so **none of its code or files in our GPL repo**; its icons only inside CIG's own
   build; its fonts are OFL, takeable from their makers. Its game-agnostic ideas, to credit when built: **a gauge**
   (one value as a number, bar, ring, graph or tape), **an annunciator** (a warning lamp, with the LEDs' warning
   levels), **a state toggle** (a state shown and switched: our synced cycle plus a screen action,
   later), **flight instruments** (heading, speed, altitude).
5b. **The LEDs**: the round buttons are LEDs (answer 5: a backend of its own, its
   buttons on the LED canvas, everything an LED does with nothing new); **the 12 touch keys are LEDs too** (
   [DESIGN.md](DESIGN.md#the-keys-as-leds-to-build)): the whole square is the light, the Screen's words on it (red while the gear is up, a blink on a warning, StarDeck's annunciator). The strips aren't. Our named colors (10 colors at 3 levels) fit its RGB as they are. **The screen's brightness**
   (0 to 10, the whole device) follows **the cockpit's one level**, moved by a button action and a slider in the title bar (
   [DESIGN.md "Brightness"](DESIGN.md#brightness-one-level-for-the-cockpit)).
6. **When SideStick stops or crashes**: a clean stop sends the close frame, the device clears its screen
   and puts its blue back (free); a crash leaves the last labels until the next start clears them: harmless, nothing
   runs from a label.
7. **Other models**: **the Live is tested**; the models speaking the same protocol (foxxyz: Live S, CT,
   Razer's Stream Controller) **"should work"**, each with its layout as a small table marked untested; one joins the
   tested devices once a tester has tried it. The release notes say "tested on the Loupedeck Live".
8. **The engine**: a second input backend beside DirectInput; a reader thread
   per device waking the run loop, as the telemetry does; the screens drawn and sent on a writer thread, only when a
   label changes (a font rasterizer in the engine, not egui's); identity from the USB serial number (DESIGN.md
   "Device identity"); the doctor's finding when another app holds the port (answer 6); no HidHide.
   *The three performance questions*: (1) its inputs are a device's, nothing more per update; a screen action works
   out its text only when what it shows changes; (2) two threads per device off the hot path, their numbers
   (readings a second, frames sent) in `run --stats`; (3) no budget change.

### The Loupedeck's review

Read against today's code (`crates/input`, the device map, `run.rs`, press to find, the doctor). **Sound: no change in
`crates/core`'s engine for step 1**, a Loupedeck fits what the backends hand over today (`DeviceInfo`, `Snapshot`).
Its three questions are answered below.

**What holds**: the inputs (point 1: 38 buttons and 2 axes, under DirectInput's own 128 and 8); a joystick's life
(bound on sight, its card, the pre-map, modes, conditions, dropouts) for free; the identity (the serial is in the USB
device's ID, the serial port listed without opening it); games never see it.

**What clashes with the code as it is**:
1. **One owner for the port.** DirectInput lets everybody read a stick at once and the app counts on it: press to find
   keeps its devices open while paused, Switch on doesn't wait for it to let go, the checkup opens them again. A serial
   port opens once. So **one thread per Loupedeck holds the port for the whole process**: press to find, the engine
   and the checkup each get a reader on it. The keys' labels then stay through On and Off, too.
2. **A knob's click is shorter than a reading.** The engine reads a device's state, not its events: a click there and
   back between two readings is lost and the knob sends no "up" at all. So the thread makes each click a short press and
   **queues them**, played one after the other at a set pace, whoever reads. The length is a compromise: games look at
   buttons 30 to 60 times a second; the probe's fast spin was a click every 20 ms. Start: 30 ms down, 20 ms up (20 clicks a
   second), tuned by hand; a turn the other way drops what's left of the first one's queue.
3. **The doctor would call it red, "isn't hidden from games"**: HidHide can't know it. A device no game can see is left out of that check.
4. **The doctor would ask to calibrate the strips.** Nothing to calibrate on a touchscreen: they count as done, no
   "Calibrate" on the card.
5. **Windows' doorbell only rings for HID devices** (`changes.rs`): plugging the Loupedeck in would wait for the 10 s
   safety listing. The serial ports' own notification joins it.
6. **"The user's name for a key" doesn't exist**: devices have names, their inputs don't. The screen action brings it (answer 1).

**What's missing**:
7. **The port held by another app** has to be said in step 1 already: the device is listed, so its card would say it's
   there while nothing reads it. The doctor's finding (answer 6 above) comes with step 1.
8. **Point 8's two threads become one**: a serial port can wait on a reading and a drawing at once (overlapped I/O);
   a key's picture took about 1 ms to send. A drawing goes out one key at a time, so a touch never waits for twelve.
9. **No font to ship**: Windows draws the text itself (GDI, already in our `windows` crates), in any language.
   No new dependency in step 1, the serial port included.
10. **The strips' glide** runs in the same thread, a step every 10 ms for 150 ms, then only the finger's readings.
11. **The numbers are forever** (a profile stores "button 5"): **the round buttons 8, 1, 2 … 7 from the left**: the device prints 0 to 7 on them, a
    button can't be 0, then the touch keys 9 to 20 (each shows its number), the knobs' presses 21 to 26, their turns 27 to 38 (knob 1 left, knob 1 right, …).
    The knobs count down the left column, then the right one. The strips are Slider 1 (left) and Slider 2 (right).
12. **A finger held on a key while the cable drops**: released, as any device's button ([D4, D15](EDGE_CASES.md#device-identity)): nothing to add.
13. **The screen between two keys**: a finger sliding from a key to its neighbor holds the key it started on until it lifts
    (a phone's way), so a sloppy press never presses two.

*The three performance questions, step 1*: (1) nothing new per update, one more device to read; (2) one thread
per Loupedeck, off the hot path, waking the engine as DirectInput's event does; its readings and drawings a minute go in
the session log; (3) no budget change.

**The three answers**:
1. **What a key shows is the "screen" action's, all of it** (the planning pass, point 4: names, colors, icons, telemetry):
   no names for inputs of their own. **Step 1 shows the numbers only**, the rest comes with that action (step 4).
2. **A strip starts at the bottom** by default. Later, **set from the game's telemetry** so it agrees with the game: not in step 1.
3. **Taken on sight: yes**, "Ignore this device" gives it back. The Stream Deck stays opt-in, as planned.

### Step 1 as built

The review above, point by point; the code is in `crates/input/src/loupedeck/` (`wire`, `pad`: pure; `hub`, `port`, `draw`:
Windows) and `crates/input/src/devices.rs` lists and opens DirectInput's devices and the Loupedecks alike.
- **Held from the moment it's bound** until SideStick closes or it's ignored, On or Off, by the device map's backdoor. Each
  connection made or lost is a line in the session log ("Loupedeck Live: connected") and everybody looks again.
- **A strip's ends** are reached 20 pixels before the screen's: a fingertip's middle never touches the edge. To tune by hand,
  as a click's 30 ms down and 20 ms up (`pad.rs`).
- **"Another app is using Loupedeck Live"**: the doctor's, at the level of a device not plugged in; SideStick tries again
  every second.
- **Not calibrated, not in the checkup, never "not hidden from games"**.
- **A bar in each strip**: white, filled from
  the bottom in a gray outline, on the keys' black, following the value (the glide too). **The whole strip is sent each time** (2 ms,
  one strip every 15 ms at most, `bar.rs`): sending only the rows that change left a white line behind.
- **The screen goes black as the window closes**: the engine takes up to a second to stop,
  the device's own clearing came after. The whole screen in black takes 14 ms, the inputs are still read until the end.
- **Left as the device has it**: the brightness, and the round buttons' colors until step 2 (below). The keys show white numbers on
  black, nothing on them changes under the finger: that's the screen action's (step 4).
- **Only the Live** is recognized: the others' layouts (point 7) wait for someone with one, as their inputs' numbers are
  forever.

### Step 2 as built: its lights

The 8 round buttons are LEDs like any other (the planning pass's point 5b), so the device's own
colors, a mode's colors, the LED actions, blinks, sequences and app signals reach them with nothing new in the engine.
- **Their names**: "round 0" to "round 7", as printed on them, `round:0` to `round:7` in the files. `round:8` is
  read as the 0 (button 8): the 13.5 build saved it. **Placed already** on the LED canvas, in a row: no Find my LEDs and no
  groups, as a DualSense's.
- **The touch keys**: white numbers on black in this step, their color the screen action's. They are LEDs since ([DESIGN.md](DESIGN.md#the-keys-as-leds-to-build)).
- **A round button nobody sets is dark** while SideStick runs, On or **Off**.
  The device gets its own blue back when SideStick closes.
- **Plugged back in**, the device answers before its boot is over, which then lights the 0 in green: the colors are
  sent again every second for 10 seconds after a connection.
- **After a crash**, the notifier clears the screen and gives the buttons their blue back (better than the planning pass's
  point 6, where the last labels stayed until the next start).
- **How**: the third LED brand (`LedBrand::Loupedeck`). The LED thread hands the colors to the thread holding the port, which sends
  only what changed.
- *The three performance questions*: (1) nothing new per update; (2) no thread, no wait: a color is 13 bytes, under 0.1 ms; (3) no budget change.
- **Not in it**: the brightness function ([DESIGN.md](DESIGN.md#brightness-one-level-for-the-cockpit)).

## A key's look and a game's design

**Agreed in outline, not scheduled**: after [the keys as LEDs](DESIGN.md#the-keys-as-leds-to-build). For any device with screens, not the Loupedeck alone.

1. **The user picks a look, never builds one.** One row in the Screen window, "Look": small live pictures of their own key, a click picks one. Seven: **Text**, **Icon**, **Number** (today's), **Ring** (a full
   circle; a centered axis fills both ways from the top), **Dial** (a needle, turned to any of four sides: flaps to the right, a pitch trim to the left, a rudder trim down; **the low end always at the bottom**, the right side a mirror of the left one; at the left on the two others), **Bar**, **Graph** (its last seconds).
   To set besides: the name, the icon, the dial's side, "From" and "To" only when the range can't be known (an airspeed). The rest sets itself: a zone on that input shows as a mark.
   No thickness, corner or font to set: if people ask, one more look, never one more setting. The ring and the dial first; a strip's part keeps the number and the bar.
2. **A key is drawn in layers**: its light (the whole square, an LED as any other), the ornaments and the gauge or the icon, the words. **The light always wins.** The words, and an SVG icon with them,
   are in the design's light or dark ink, whichever reads best on the light; a user's own picture keeps its colors, the light in place of its black (point 9).
   **The ring and the ornaments have the design's own color**, the same on any light; on one too close to it, a thin edge in the words' ink keeps them readable.
   **A Screen's light on parts of its key** (agreed on a sketch, not seen on the device). In the Screen's LED editor "This key" becomes three targets, **Background** (today's, the default), **Data** (the number, the icon, the needle or the bar: never the
   words) and **Ring** (a frame on a look without one), one color on several if wanted, dropped on the key's picture or picked by a click. Each is an LED as any other (blink, waits, the game first);
   one with no light shows the design's. A mode's colors, the device's own and the app signals reach the background only. Known weakness: a colored number reads worse than a black or white one (red on blue), an edge or not.
3. **A design is a set of files**: a font, two inks, a fixed color, line styles, frames, the drawings of each look, icons. No code in it. It never changes what a key says nor where: the name, the value and the zones
   keep their places, so a deck learned in one game is learned in all.
4. **One per game, in its add-on**, SideStick reads and draws it; **SideStick's own is the first one**, in the same format: the default, and what fills in for a look an older design lacks.
   **The profile picks**: its add-on's design, or SideStick's (one choice, "The game's design" or "SideStick's").
5. **A design ships fixed**: not opened to users, no editor. A designer who wants to help works with us, and the result ships inside the add-on.
   **The format is the real cost** (an add-on and SideStick are updated apart, so a design out there is read for good): private until SideStick's own and one game's exist.
6. **Fonts and icons**: from free sets, their licenses checked (Material Design Icons, Lucide: neither has a landing gear), not drawn by us; a game maker's own only in that game's add-on, as its license allows, never in SideStick.
7. **How to draw it**: [resvg](https://github.com/linebender/resvg) (["The Stream Deck"](#the-stream-deck-as-an-input-device), point 5), so the window's preview and the key are one picture. **Measured on a Mac** (Apple's chip, one thread, resvg 0.51, fonts in memory,
   36 keys in three designs, 4,320 pictures at 90 × 90): **0.09 ms a key on average**, read, drawn and turned into the device's 16-bit colors; 0.17 ms for all but 1 in 100, 0.5 ms the worst. 12 keys: 1.1 ms; 12 keys at 20
   pictures a second: about 2 % of a core, on the device's own thread. Nothing to cache. **To measure on Windows** before adding it, with the sending to the device, likely the slower part.
   **At 90 × 90 pixels** the lines hold from 1.5 pixels up; thinner ticks fade, and so does a thin font under 14 pixels. To judge on the device. The keys' pictures can then be tested without one, a tool of ours only.
8. **Later, maybe**: a key grayed while its game is away or its press can't work.
9. **A user's own pictures** (the Icon look, a file of theirs; tried on a finished icon pack at 90 × 90, not on the device). Packs are mostly finished pictures: a black background, the name and a frame drawn in, nothing see-through.
   - **The light takes the place of the black**, the darkest shades blended so the edges stay smooth. No light: the picture as it was made. Nothing to set, nothing to detect.
     A see-through picture gets the light behind it, its own black kept.
   - Known limits: a part of the picture close to the light's color fades (a red bolt on red); a picture with no black hides its light: the light goes on **Ring** then (point 2), a frame around it. Turned down: a frame for every picture (always
     readable, but the key no longer lights whole).
   - **No name set: the picture fills the key**, as its name is often in it.
   - **Each of the Screen's two texts can have its own picture** (gear up, gear down).
   - **PNG and JPG.** An animated GIF: later, maybe.

## The Stream Deck as an input device

**Parked**, after the Loupedeck: no device to test on. Asked after reading CIG's StarDeck (its Stream Deck
plugin, "The Loupedeck as an input device", point 5).
1. **SideStick takes the device, opt-in per device** ("SideStick takes this Stream Deck"), as the Loupedeck: full
   control, our modes and conditions, one place to set things up. **What we bring is the simpit's integration, modes
   and such**. Elgato's app has to let go of that device: said plainly, someone with a spare deck the case
   in mind. **Not a plugin inside Elgato's app**: a second product, our modes and conditions lost, a redo of
   CIG's own.
2. **The Loupedeck's work carries over**: a backend beside DirectInput (a plain USB device, no game sees it; open
   libraries exist, their licences checked then); the keys buttons with [**the Screen action**](DESIGN.md#the-screen-action), each an LED with its words on it, as the Loupedeck's; the Stream Deck +'s dials encoders ("Encoder to axis"), its touch strip a strip. **So the Screen
   action stays device-agnostic** in the Loupedeck's build.
3. **When**: someone has a device; built with one to test on, as the Loupedeck.
4. **How it talks, read not tried**: [Elgato documents it](https://docs.elgato.com/streamdeck/hid/general) (plain HID). A key takes a whole picture: JPEG, 72 × 72 on the Classic (turned 180°), 96 × 96 on the XL, 120 × 120 on the +;
   BMP, 80 × 80 on the Mini. The +'s strip is one of 800 × 100. So a key drawn whole, its light and its words in one picture, is what both devices want. Not said there: what happens while Elgato's own app runs.
   StarDeck doesn't help here: it talks to Elgato's app, never to the device.
5. **How StarDeck draws a key** (an idea for the icons and the gauges, ours to write): each key an SVG made of layers (background, art, text or gauge), turned into a picture by [resvg](https://github.com/linebender/resvg)
   (Apache-2.0 or MIT), drawn again only when it changes. How long it takes per key: to measure before choosing it.

## The doctor and HID Maestro

[HID Maestro](https://github.com/hifihedgehog/HIDMaestro) (MIT, 2026) makes virtual controllers like vJoy, with a
driver outside the core of Windows (user mode) and any name per device. JG Ex is moving to it, and its own notes say
installing it breaks vJoy and ViGEm. **Not an output for us** (vJoy is stable and proven, a tool
that doesn't let others live makes them suspicious, the gain is little past the device names); watched.

**The idea: a doctor check** for a user coming from JG Ex with Maestro in place of vJoy: SideStick then has nowhere to
send its outputs. The doctor names it in the user's words (Maestro found, no vJoy: what to do), and Maestro's
virtual devices are never offered as physical devices in the device list. How to recognize the driver and its
devices: to find out on a machine that has it.

## Later edge cases

- Vendor built-in mode switches (e.g. Virpil VMAX 5-way shift modifier: buttons report different numbers
  depending on a rotary position). Not supported for now (EDGE_CASES L3). Supporting them means the cheat
  sheet shows a page per position, and working out how they interact with our own modes.
- Latch desync (EDGE_CASES M2): a missed or doubled detent click inverts the latch state. Newer VPC devices
  use separate in / out buttons (self-healing), but they are a pain for another reason: to discuss.
- Latch (parked): a click on one button sets a held output, a click on another clears it.
  Thin use case: two click buttons already go to the game as they are (one toggle binding, or separate on / off
  bindings); a detent held "in" comes from the VPC software or from our Zones (a zone button is held while the
  lever is in it). Two ways were weighed: on the vJoy output (barely more than two buttons on one output) or as
  a virtual button (geeky, and a node fed by two devices has no natural home in a stack GUI).
- Live patches between modes (EDGE_CASES M6, M7): a child mode's edited stack keeps following its parent, with
  only its own changes on top, like a git merge. Attractive, but full of edge cases (conflicts, deleted or moved
  actions). Copy for now.
- Cutting a click short (EDGE_CASES O8): a click runs to its end whatever its conditions do, because that's what
  happens most (a mode change or a released modifier right after a flip). For a long click doing an in-game
  "hold to eject" behind a safety cover, closing the cover should abort it. If we need it: a per-condition
  option "cut it" (cut the running click when this condition drops), with "cut it" as its default.
- Chords (A and B together do X, A alone and B alone do their own thing): dropped from the Buttons module.
  Conditions, temporary modes and macros cover modifier + button and sequences. A real chord is
  tricky: A's own action must wait a short window to see if B follows (lag on every press of A), and two inputs
  feed one node (fan-in).
- Making the game see one kind of device (a virtual gamepad with the mouse as its right stick, or keys and mouse
  movement from the stick), for games that flip modes on mixed inputs: **dropped**. A mini stick
  already turns into buttons (zones), and the mouse as a stick feels terrible.
- Buttons you never use (after some sessions, the inputs that did nothing in a game): **dropped**.
  The editor already shows the free slots, and nobody would act on the list.
- Double tap (no real need felt, but could be interesting). Catch: a single press on a button
  that also has a double tap must wait the double-tap window to know, so it lags.
