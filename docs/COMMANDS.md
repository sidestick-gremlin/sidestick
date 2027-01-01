# Commands

The commands worth knowing to try the app and check it works, as of today: a new
command comes in when it lands, one that's no longer useful goes out.
For the words used here, see [GLOSSARY.md](GLOSSARY.md).

Run everything in **Terminal** (PowerShell), from the repo's folder.

## Get the latest version

```
git checkout main
```
```
git pull
```

## Build and test

| Command | What it does |
|---------|--------------|
| `cargo build` | Builds everything. The app ends up in `target\debug\SideStick.exe`. |
| `cargo test` | Runs every automatic test. Ends with `test result: ok` for each crate when all is well. |
| `cargo test -p sidestick-core` | Only the core tests (mappings, curves, deadzones, profile files). |
| `cargo test -p sidestick-game-detect` | Only the game detection tests (exe patterns, switching timings, game events). |
| `cargo test --release -p sidestick-core --test benchmark -- --ignored --nocapture` | The evaluation benchmark: profiles sized like a real setup and 10× that, the time per update against the 0.5 ms target. CI runs it too (fails only above 5×). |
| `cargo deny check` | Every dependency: a GPL-3.0-compatible license, no known security advisory (`deny.toml`). Ends with `advisories ok, bans ok, licenses ok, sources ok`. CI runs it too. Install once: `cargo install cargo-deny --locked`. |
| `python tools/guide/build.py` | Builds the tester guide's site (the guide's pages and the recipes) into `target\guide\site`. Open `index.html` there: it works from the file, search included. Needs Python 3.11+ and, once, `pip install -r tools/guide/requirements.txt`. Ends with `Offline: nothing loads from the web.` |

**A version's zip, or a tester build's** (DESIGN.md "The release zip"), on a Windows PC, from `main` clean and up to date with GitHub:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Public
powershell -NoProfile -ExecutionPolicy Bypass -File tools\release.ps1 -Tester 1
```

`-Public` makes the version `Cargo.toml` says, for everyone (`SideStick-0.9.0.zip`): only from the public repo, with its section
in `CHANGELOG.md` (`## SideStick 0.9.0`) dated, no tester build left there and no link to a private repo
in the exe. `-Tester <n>` makes a tester build of it.

It builds the release exe in `target\release-zip` with the version, tester build, date and commit written in (About
says "Version 0.4.0-t1 (2026-11-30, b132b7d)"), checks
that no personal path is inside, builds the guide (Python
3.12, a venv in `target\guide-venv`), then writes `target\dist\SideStick-0.4.0-t1.zip`: `SideStick.exe`, `guide\`,
`CHANGELOG.md`, `LICENSE` and `THIRD_PARTY_LICENSES.html` (every crate's notice and license, by cargo-about; a
license it can't place stops the build). Ends with a
`release: …zip (… MB)` in green; any stop is one red `release:` line saying
why. `-Draft` builds from any branch, changes included, as `…-t1-draft.zip`: for trying it, never shipped. Then try
the zip unzipped outside the repo with `APPDATA` on an empty folder; publishing is a step of
its own. An add-on is built and released from its own repo.

**The signed list of add-ons**, once an add-on's zip was tried (`sidestick-msfs-1.0.zip`) and before its release, on the PC that has the key:

```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\addons-list.ps1 -Zips <the zip, as it was tried on this PC>
```

It takes the published list, replaces that add-on's entry with one for this very zip and writes `target\dist\addons-1` (`-FirstList` for the very first one). A zip
that is already published is downloaded and compared: a difference stops it, nothing is signed. The zip is released first (its repo's release `v1.0`), then the list goes on
our site as it is; then the same command with `-Check` downloads both and checks them as SideStick does.

`cargo run -p sidestick-app -- <command>` builds the app if needed, then runs it. Everything after `--` goes to
the app. `cargo run -p sidestick-app -- --help` lists the app's commands. **No command opens the window**, as `gui`
does: a double-click on `SideStick.exe` (what a tester does). Our builds are console programs: started that way,
the app lets go of the console Windows made for it (a flash); from a terminal it keeps it (the `launch:` lines). **The
zip's exe is a windowed program** (`--features windowed`, `tools\release.ps1` only): no console
at all; a command typed in a terminal (`list`, `record`…) still prints there, after the prompt.

## App commands

### `doctor`: is the setup ready for a profile?

```
cargo run -p sidestick-app -- doctor
cargo run -p sidestick-app -- doctor "SC_test_01"
```
The doctor's light check, in English: a summary line ("All good · 1 note", "1 thing to fix"), then its lines in
their fixed order (vJoy, HidHide, Devices, LEDs, Administrator, Last session, Checkup), each finding under its
line as `[red]`, `[orange]` or `[note]`. For the profile given (a file or a name), else the one Switch on starts
with. It reads vJoy (installed, enabled, DLL and driver versions, each device's layout and who holds it), HidHide's
own settings (its switch, whitelist and hidden devices, no admin rights needed), the devices, the LED tools
running and who runs as administrator. Ends with "Switch on is refused…" when a line is red (exit code 1).

Expected today, Joystick Gremlin closed: `All good · 1 note` while the checkup has never run or was put off (its note: run it from the
doctor's window), `All good` once it has. Run the same exe from a folder HidHide doesn't whitelist: HidHide's line goes red ("add … to its
whitelist"). The window says the same findings as notifications (Off: a moment after the start or a device change;
On: also when the game in front changes).

Read-only, safe any time, Joystick Gremlin can stay open (it then says which vJoy device it holds).

**An LED model's share** (DESIGN.md "LED control", unknown devices): the text the share dialog would show for a device,
by its USB IDs (`list` shows them, "VID 3344, PID 40D7"):

```
cargo run -p sidestick-app -- doctor --share 3344:40D7
```
Expected: "SideStick: a device's LED details", the device, its USB IDs, firmware, how its LEDs are sorted (a Virpil:
"a brand we know"), then each HID interface (MI_00, MI_01…) with its usage page, report IDs, "Sent on" (the pages of what can be sent to it: a
vendor page there is what makes the doctor ask), longest reports and Windows' description in hex (about 0.5 to 1.5 KB each). Read only. **To try the toast, the card and the dialog**
without an unknown device, on an APPDATA copy: `$env:SIDESTICK_DOCTOR_FAKE = "led_unknown"` in the terminal before `gui`, dev builds only (a "Mystery panel"); "No thanks",
"Copy" or "Send by email" mark it asked (once the details reached the clipboard) in the copy's
`settings.toml [doctor] led_asked`. "Send by email" then
says a new email is open, or, when Windows has no mail app for `mailto:`, that none opened and the details are on the
clipboard for an email to us (the right button then reads "Close", as after "Copy"). To see the other answer than your
PC's, set `$env:SIDESTICK_FAKE_MAIL = "opened"` (or `"none"`) in that terminal first: dev builds then say it without
opening anything. `$env:SIDESTICK_FAKE_COPY = "fail"` fails every copy (the share says "Not copied" and opens
no email; the doctor's "Copy path and open HidHide" toasts "Not copied"), `$env:SIDESTICK_FAKE_HIDHIDE = "fail"` makes
"Open HidHide" toast "HidHide didn't open" without starting it (dev builds only). **"Open a GitHub issue"** (the third button, beside "Send by email"): our bug form opens in the browser, pre-filled; close it unsent when trying. `$env:SIDESTICK_FAKE_BROWSER = "none"` says no browser opened, without opening one.

**Send a report** (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor"): one dialog from three
places, Off or On: the doctor's foot (a beetle icon, bottom right), the "Last session crashed" card ("Send a report…" beside
"Show in folder") and the status bar (the beetle between About and "?"; its hover says "Report a problem: …"). Expected: "Send a report", a box
"What happened? (any language)", then "This is all that goes:" over the whole text, "Gathering…" for a moment the first
time: the version and time, "The doctor, now" (the summary and each line, as `doctor` prints them), "The last checkup"
(not built yet), the session log's last 10 minutes (its heading line always; older lines counted as left out) and "The
newest crash" (its crash file, else its entry in `logs\crashes.log`, or "(none)"). What you type shows at the top of the
text as you type ("== What happened (in the sender's words)"). No user name, PC name or user folder anywhere
(`%USERPROFILE%`, `%USERNAME%`, `%COMPUTERNAME%`…), our exe's folder as `<exe folder>`. "Copy" and "Send by email" as
the LED share's (the same notes, `SIDESTICK_FAKE_MAIL` and `SIDESTICK_FAKE_COPY` too); the email's subject is
`[SideStick report] problem: <your first line>` (or the doctor's summary when you wrote nothing), `crash: …` from the
crash's card (its error when you wrote nothing). Nothing is written to your settings. When the session log is younger
than 10 minutes (just launched, just switched on), the log before it comes too ("The session log before it").

**"What happened"** (DESIGN.md "The doctor" point 9, step 5): "Last session" sits at the top of the doctor's window at
all times, a title (a green check when it ended normally, no card). After a crash or a stop by itself, the window opens
by itself (Off, not on first run) with "⚠ Last session" and an orange card: "The last session crashed" (or "switched
off by itself"), one sentence on the cause and what to try ("vJoy stopped answering. Restart the PC if it happens
again.", "Something went wrong inside SideStick. Sending us a report helps us fix it.", "And 2 more crashes before
it."), then "Show in folder" (a crash), "Send a report…" and "Got it". **Got it**: the card turns to a gray note ("Show
in folder" and "Send a report…" still on it) until the next start; that start says nothing more. A stop in this
session: "⚠ This session" above it, red, with the stethoscope red and the window's title "Switched off by itself" until
Got it. A session that just ended badly (power cut, blue screen: no end line, no crash) is only a gray note under Last
session ("The last session didn't end normally"), no window. The session log says what was read: `last session: Some(LastSession { end: Crashed { … } … })`.

**"Turn vJoy on"** (DESIGN.md "The missing helpers' planning pass"): the red "vJoy is disabled" card has a **Turn vJoy
on** button (Off only; grayed while a linked game runs, the card saying "Close {game} first…"). Windows' admin prompt, then the button grays as "Turning vJoy
on…" and Switch on waits (the doctor's "vJoy is being changed", gray) while the driver comes back (about 5 s). Then the doctor checks
again: the card goes ("vJoy: fixed"), or stays and adds why ("Windows' admin prompt was declined: nothing changed.", the
button kept; or "That didn't turn it on: tick "Enable vJoy" in vJoy's configuration tool.", the button gone). The session log: `vjoy: turning on, as
admin: …` then `vjoy: on after 4.2 s` (or `vjoy: Turn vJoy on: Failed(…)`).

**The checkup** (DESIGN.md "The checkup is the deep probes"): the doctor's Checkup row, **Run**: a dialog over the
doctor (Run grays while a linked game runs: "Close {game} first"), **Run the checkup**: 3 s "Hands off your devices"
with the calibration's ring, a spinner for vJoy, then the last checkup: Windows' device list ("Lists and opens your devices
in 150 ms"), each vJoy device ("vJoy 1 passes values on (0.3 ms)", orange "vJoy 1 has a calibration in Windows: games get it
rescaled" when it moves off the values written (try it: `joy.cpl`, a vJoy Device, Settings, Calibrate with the app On,
the stick only halfway; "Reset to default" after), or "vJoy {n}: skipped (another program uses it)"), and each
device's numbers **from its calibration** with its noise now ("1000 Hz · noise at rest ±0.05 % · now ±0.06 %", yellow when
twice as noisy, or gray "Not measured yet: calibrate it"). Calibrating a device (to the results, then Apply) records them.
The Checkup row then says "done" (or its finding). From the command line, read-only unless `--vjoy` (it moves vJoy's
outputs for a second: Joystick Gremlin closed):

```
cargo run -p sidestick-app -- checkup
cargo run -p sidestick-app -- checkup --vjoy
```

It prints the same, in English, and writes `%APPDATA%\SideStick\checkup.toml`.

**"Rename…"** (DESIGN.md "Device identity", Label): a device card's cog › **Rename…**, On or Off. Its name in SideStick
only, Windows' name in gray under it; empty brings Windows' name back; a name another device has is said under the
field and "Rename" grays. HidHide's lines and the doctor say "ours (Windows')". (`sidestick bind N --label` still
renames from the command line, without the checks.)

**"Which device is this?"** (DESIGN.md "Device identity"): a plugged-in device that may be one we know. To try it without changing a device, on a copy of
your setup with SideStick closed: edit the copy's `bindings.toml`, the device's `name` (the one Windows gives, not its `label`) and its `buttons`. Then Off, on home:
its card says **"One like it is plugged in → Is it this one?"** (red when the profile needs it, orange when optional or unused). A click opens the
window: move the device and its card moves, what differs under it, nothing picked beforehand. Pick it: online again with everything it had. Pick **A new device**: a card of its own. The cog
takes either back (**Not this device…**, **Not a new device…**) and the window asks again. While On: the line stays, its hover says to switch off first. The session log:
`devices: confirmed: the one plugged in is …`, `devices: picked as a new device: …`, `devices: pick taken back: …`.

**"Tell them apart"** (DESIGN.md "Identical devices", point 1): which of two identical devices without a serial is
which.
A twin's cog › **Tell them apart…** (grayed while On): the two cards side by side, each in its color. Move one stick: its
card glows, "moving"; pick its name in its dropdown, the other card takes the other one and the colors swap. **Done**:
the cards on home swap (each label now reads the other stick), its calibration, checkup baseline and health with it;
the profile follows the right hand (Switch on and check in the live output). **Cancel** writes nothing; running it
again is the fix (no Ctrl+Z, D21). The session
log: `devices: twins told apart: …` (or `twins named, none moved`).

### `list`: which devices the app sees

```
cargo run -p sidestick-app -- list
```
Each input device with what identifies it: name, USB IDs (VID / PID), its axes, buttons and hats, serial number
and USB path. `bound:` says which internal ID it has (see `bind` below), `not yet`, or `maybe …` when it looks
like a device bound before that changed (firmware update, new layout).

Then the vJoy devices (outputs): vJoy version, and for each vJoy device its axes, buttons, hats and who holds
it: `free`, or `in use by <program>` (Joystick Gremlin or the app itself while it runs). For example:
`vJoy 1` = 125 buttons, `vJoy 2` = 126, `vJoy 3` = 127, all `free` with Joystick Gremlin closed.

Then HidHide: `not installed`, `running, and hides nothing from this app`, or `running, and hides 4 game
controllers from this app` with each one (and its label when it's bound) and the exe to add to HidHide's
whitelist (HidHide Configuration Client, Applications tab): `target\debug\SideStick.exe` in the repo's folder.
A bound device hidden that way shows as `Bound but hidden from this app by HidHide`. `list` compares the game
controllers Windows has with the ones it sees; `doctor` reads HidHide's own settings.

Read-only, safe any time, Joystick Gremlin can stay open.

### `bind` / `unbind`: give devices their internal ID

Profiles name devices by an internal ID, never by USB IDs. This PC's bindings file links each ID to the real
device: `%APPDATA%\SideStick\bindings.toml`.

```
cargo run -p sidestick-app -- bind --all
```
Binds every connected device that has no ID yet (numbers as in `list`). Then `list` shows each one as
`bound: "<label>" (<ID>)`.

- `bind 3 --label "Right stick"`: bind device 3 (or rename it, if already bound).
- `bind 3 --id <ID>`: **rebind**: device 3 takes over an existing ID, with every mapping using it. For when
  `list` says `maybe …` (a firmware update changed the device), or to swap in a replacement device.
- `unbind <ID>`: forget an ID. Profiles using it see that device as offline.
- `--bindings <file>` (any command): use another bindings file, e.g. to try things without touching yours.

What to expect: plugging a device into another USB port changes nothing (same serial number). Changing its
buttons or axes in the VPC app keeps it bound, and `list` tells you once what changed. A device with a new PID
(firmware update) but the same serial and vendor ID is still that device: it stays bound, with an orange notice
([EDGE_CASES D11](EDGE_CASES.md#device-identity)). A new name (or no serial to go by) shows as `maybe` and is never rebound
without you.

### `passthrough`: the basic remap profile

```
cargo run -p sidestick-app -- passthrough 1=1 2=2 3=3 4=1 -o my-passthrough.toml
```
Writes a profile where every control of each device goes straight to a vJoy device: `4=1` = device 4 (as
numbered by `list`) → vJoy 1. Devices not bound yet are bound on the way. For example:

```
1. LEFT VPC Stick MT-50CM3 → vJoy 1: 41 controls
2. VPC VMAX Prime Throttle → vJoy 2: 63 controls
3. RIGHT VPC Stick WarBRD → vJoy 3: 35 controls
4. VPC ACE-Torq Rudder → vJoy 1: 1 control
```
An axis keeps its name if it's free on that vJoy device, otherwise it takes the next free one (the rudder's Z
lands on vJoy 1's rz, since the left stick uses Z). A calibrated axis that rests at an end (a throttle, a brake) starts
one-sided. Buttons keep their number, or take the next free one.
Anything that doesn't fit is listed as `Left out:`. Without `N=V` pairs: device 1 → vJoy 1, 2 → 2, …
`--force` replaces an existing file. Writes files only, safe any time.

**New inputs on a device** (a button added in the VPC app): `run` says `not used by this profile: button 1`.
To map them:
```
cargo run -p sidestick-app -- passthrough --add-new my-passthrough.toml
```
Maps only the inputs the profile doesn't use yet, each on the vJoy device its device already goes to, on free
outputs. Expected with the rudder's new button: `VPC ACE-Torq Rudder: button 1 → vJoy 1 button 36`. Every
addition is listed, the old file is kept as `my-passthrough.toml.bak`, nothing else changes. Run it again:
`Nothing new to map`.

### `link`: link a profile to a game

Start the game (up to its menu), then:
```
cargo run -p sidestick-app -- link "Star Citizen"
```
(a profile's name, or its file). It lists the programs running with a window, most likely game first,
launchers and overlays last:
```
  1. StarCitizen.exe              C:\RSI\StarCitizen\LIVE\Bin64  "Star Citizen "   ← most likely
  …
  6. RSI Launcher.exe             C:\Program Files\Roberts Space Industries\RSI Launcher  "RSI Launcher"
Which one is the game? Number, or Enter to cancel:
```
Type its number: `Added: C:/RSI/StarCitizen/LIVE/Bin64/StarCitizen.exe`. Run `link` again with another build
(PTU on D:): it offers one pattern for both, `**/RSI/StarCitizen/*/Bin64/StarCitizen.exe` (Enter to accept,
`a` to keep both paths, `c` to cancel). Once the pattern matches: `Already linked`. The old file is kept as
`.bak`; comments in the profile aren't kept. Restart `run` to use it.

**A game you don't know the exe of**, or one behind a launcher: record its launch instead.
```
cargo run -p sidestick-app -- link "My game" --watch
```
Run it **before** starting the game, launch the game the way you usually do (launcher and all), play a moment,
then come back and press Enter. It lists the programs that were in front, longest first, with what speaks for
each. Expected with Wuthering Waves:
```
  1. Client-Win64-Shipping.exe    C:\…\Wuthering Waves\Client\Binaries\Win64   (Steam: "Wuthering Waves", in front 54.6 s, started by steam.exe, ← most likely)
  …
```
Enter takes the first one when it looks like a game; otherwise type a number. Launchers, overlays, terminals and
Windows' own windows are left out. Games installed through Steam, Epic or GOG show their real name.

**`link` learns.** The program you pick is remembered as a game (by its full path, with its name), and comes
first next time: `picked before: "Wuthering Waves"`. In a recorded launch, the programs you didn't pick get a
helper mark; from 2 marks on they're never offered first. To see or correct what this PC learned:
```
cargo run -p sidestick-app -- known
cargo run -p sidestick-app -- known --forget KRWebView.exe
```
For example: `Wuthering Waves` under games, `dwm.exe` and `krsdkexternal.exe` with 1 mark each. The file is
`%APPDATA%\SideStick\known-programs.toml` (plain text, safe to edit).

### `backup` / `restore`: keep your setup safe

```
cargo run -p sidestick-app -- backup
```
Zips everything in `%APPDATA%\SideStick` (profiles, bindings) into `Documents\SideStick backups\SideStick
<date>_<time>.zip`, and lists what's in it. `--to <folder>` puts it elsewhere.

```
cargo run -p sidestick-app -- restore "<the zip>"
```
Puts a backup back, only with the app closed (it says so otherwise). What's there now is backed up first (next to the
zip), so a restore can be undone the same way. It writes the zip's files over the folder (files not in it stay), and
still takes an old profile zip from "Archive" (tester builds 1 to 3): a preset already there is kept, not replaced.
Both restores check the zip before anything moves. Only SideStick's own files go back (settings, bindings,
profiles and their presets, captures, recordings, crash reports, with their `.bak` copies): anything else in the zip is
left out and named ("Left out, not SideStick's"). One of ours that isn't text, a name pointing outside the folder or
there twice, over 1 GB in all or 256 MB in one file, or a profile, preset, bindings or settings file from a newer
format: refused, nothing touched, the reason said. The session logs inside a zip aren't restored (the ones here stay).
A backup zips only SideStick's own files.

**In the window** the cog's Settings, "Your setup", has **Back up everything** (the same zip, the session logs left out) and
**Restore…** (pick a zip, a question, then the app closes and opens again on it): that restore **replaces** the whole
setup, the setup before zipped first and the old folder moved aside as `%APPDATA%\SideStick before restore <date>`.
A profile's zip is refused there. A toast says it's done after the restart (or why not).

### `export` / `import`: one profile as one file

```
cargo run -p sidestick-app -- export "<profile>" --to "<file>.sidestick.toml"
cargo run -p sidestick-app -- import "<file>.sidestick.toml"
```
`export` writes the profile, its parked stacks, the presets it links and the devices it needs (no serial, no USB path,
no calibration, none of your own pictures) as one text file; without `--to`, into `Documents\SideStick backups\<profile>.sidestick.toml`.
`import` says for each device whether it's this PC's (kept), found here (same vendor and controls; name and product ID
ignored), a tie (two that fit: left missing here, the window asks) or missing, then writes it: a name taken gets
"(2)", a preset already here the same is reused, another with its ID kept beside yours as "Name (2)".

**In the window**: each profile line's **📦** is "Export…" (Windows' Save dialog), **✕** asks "Export a copy, then
delete" or "Delete" (the numbered backups stay either way). **+ New ⌄** has "New profile…" and "Import…": a tie opens
the "Which one is which?" window (move a device, say which of the profile's it is, or "None of them").

### `swap`: when Star Citizen renumbers its joysticks

```
cargo run -p sidestick-app -- swap my-passthrough.toml 1 2
```
Exchanges vJoy 1 and vJoy 2 in the profile: what went to vJoy 1 goes to vJoy 2 and the other way round, so each
device lands where the game's bindings expect it (Star Citizen sometimes swaps its js1 / js2). vJoy itself
isn't touched. Expected:

```
Swapped vJoy 1 and vJoy 2: 106 mappings moved.
   VPC ACE-Torq Rudder: vJoy 1 → vJoy 2
   VPC VMAX Prime Throttle: vJoy 2 → vJoy 1
   LEFT VPC Stick MT-50CM3: vJoy 1 → vJoy 2
```
Run it again to swap back. The old file is kept as `.bak` (the last 10 versions: `.bak`, `.bak2` … `.bak10`). Restart
`run` to use the new profile. If a vJoy device lacks room for what it gets (vJoy 1 has 125 buttons, vJoy 2
126), it says so and changes nothing; `--force` swaps anyway.

### `run`: the remapper

```
cargo run -p sidestick-app -- run
```
Runs **every profile** in `%APPDATA%\SideStick\profiles\` (`desktop.toml` and `star-citizen.toml`, say),
switching by the game in front, until Ctrl+C. Expected:

```
Running on vJoy 1, 2, 3, switching by the game in front between "Desktop", "Star Citizen". Starting with "Star Citizen". Ctrl+C to stop.
…
profile: "Star Citizen" (LIVE\Bin64\StarCitizen.exe)
"Star Citizen", 4/4 devices online, 310 updates/s, longest gap 8.2 ms
```
- It starts with the profile used last.
- A linked game (see `link`) takes over half a second after its window comes to the front: `profile: …`.
- Alt-tabbing out (browser, Discord, desktop) changes nothing: the profile stays until another linked game
  comes to the front (and has been there 0.5 s, with the previous game out of the front for 2 s).
- A profile with no linked game (like "Desktop") is only used at start, or when nothing else was used yet.
- The status line is printed by the engine itself: a selection held in a classic console (a click in it, QuickEdit)
  freezes the outputs until it ends. Don't click in `run`'s console while flying. The window's engine has no
  status line (the GUI only).

To run **one profile only**, without switching: `cargo run -p sidestick-app -- run my-passthrough.toml`.

Reads the devices the profiles use and drives vJoy. **Joystick Gremlin must be closed** (it holds the vJoy
devices: `run` says so and stops). **One engine per PC**: while the window is On, `run` refuses to start ("only one engine
per PC: the window is On; switch it off first"), and the other way round (EDGE_CASES E4). With one profile, expected:

```
Running "Passthrough" on vJoy 1, 2, 3. Ctrl+C to stop.
online: VPC ACE-Torq Rudder
…
4/4 devices online, 500 updates/s, longest gap 9.0 ms
```
- It updates whenever a device sends data (your sticks do, all the time: their sensors jitter), at least
  every 20 ms. `updates/s` follows your devices; `longest gap` is the longest quiet time between two.
- `--poll-ms 1` reads the devices every 1 ms instead (~600 updates/s, longest gap ~2 ms). If a device sends
  data without signaling it, `run` says so and switches to that by itself.
- Watch the values in a second terminal with `monitor --vjoy`: each vJoy device mirrors its physical device.
- Each device that comes online prints `ready: … (first report after N ms)` once it sends real data (the
  WarBRD: ~350 ms after a replug). Until then it drives nothing (up to 1 s; a device that only ever reads
  zeros is believed after that). A device that comes back while running (a replug, a VPC save) drives nothing
  for 1 s, whatever it sends (D18): the line still says when its first report came.
- Unplug a device, or save a change in the VPC app: `offline: …` (its outputs go neutral, its toggles and modes
  kept for 9 s), then `online: …` when it's back, with `changed: …` if its buttons or axes changed. The other
  devices keep working. Back within 9 s: toggles still on, modes unchanged, a switch that didn't move does
  nothing. Away longer: `RED FLAG: … counted as gone` (its toggles off, the modes it held ended), plus
  `RED FLAG: stuck in mode "…"` when it alone could switch out of the current mode (the mode stays).
- Ctrl+C: `Stopped: vJoy outputs back to neutral and released.`
- `--seconds 10` stops by itself.
- On exit, `run` prints the longest gap of the whole session.
- `--stats`: the status line, shorter, also shows `think 0.03 (0.11) ms, update → vJoy 0.25 (1.20) ms, CPU 1.8 %`
  (average and worst): how long the profile logic takes per update, how long from the start of an update (the
  wait for data ended) to vJoy, and the CPU the app uses (% of one core), over the last half second. "Update →
  vJoy" leaves out the delay before it, from the device sending its data to DirectInput waking us: software
  can't see that (no timestamp on the data). Targets: thinking under 0.5 ms, update → vJoy
  under 2 ms, a few % of one core. The session log always has them, once a minute. With `skip 74 %` (the minute
  line: `3400 of 4600 steps skipped`): the updates where nothing changed, whose step was skipped (DESIGN.md "The
  step skip"); the thinking time counts them too.
- **Modes**: with a profile that has modes, the status line starts with the active ones (`Combat + Missile, …`)
  and each change prints a line (`mode: Combat + Missile`). A profile starts in its `start_mode` (or the default
  mode) every time it becomes active, also when `run` switches to it for a game.
- **Repeating macros**: each start and stop prints a line, saying what stops it: `macro "Countermeasures":
  repeating until its button is pressed again` (or `while its button is held`, or `5 times`), then
  `macro "Countermeasures": stopped repeating`. Alt-tab out of the game (a profile linked to it) stops every
  macro at once, repeats included: `focus: notepad.exe lost the focus: every macro stopped`; a repeat stays off
  when you come back, and a press while away starts nothing (no queue). With a profile linked to a game, each change prints a line (`focus: notepad.exe in front`).
  The lock screen (Win+L), a UAC prompt or no window in front counts as the game losing the focus too.
- **Cycles** (DESIGN.md "The cycle"; made in the window with + Add → Cycle, `gui` below): a button with
  `rows = [{ steps = [{ vjoy = 1, button = 21 }] }, { steps = [{ vjoy = 1, button = 22 }] }, { steps = [{ vjoy = 1, button = 23 }] }]`
  sends vJoy button 21 on the first release, 22 on the next, 23, then 21 again: a 90 ms click each, a little after the
  finger lifts. Watch it with `monitor --vjoy`. Held 600 ms or more: nothing sent, the next press sends 21 again. Two
  quick presses: two clicks, one after the other. The same rows on the same button in another mode share the
  position.
  **Synced to the game** (step 5): in the cycle's editor, "Follows ⌄" picks the input (Nothing, or the fake › its
  inputs, `L:FAKE_LEVER` under "Your readings"), each row then shows its value ("→ Up"); a row past the last value says "no
  value" in orange and Done waits (Cancel puts it back), a value with no row a yellow line; the card says "Cycle ·
  follows L:FAKE_LEVER". In the file each row says the value it sets, `{ steps = [{ vjoy = 1, button = 21 }], sets = { game = "fake", state = "L:FAKE_LEVER",
  is = "Up" } }` (every row or none; the profile lists `[[game]] name = "fake"`). With the fake's lever (one of your own
  names, values 0 Up, 1 Off, 2 Down; it sits 4 s at Up, 3 s at Off, 3 s at Down, moving 1 s between) and rows Up, Off,
  Down on vJoy 21, 22, 23: switched On, a press sends the position after the one the lever is at (at Off: 23), the
  game moving it re-arms the cycle; between two positions, or with the add-on not running, the plain counter. `check`
  refuses a cycle tagged in part, one value on two rows or two game states in one cycle.
- **Notification sounds** (red flags, only while the game is in front, or always with a profile linked to no
  game): a device dropping out plays Windows' "Device Disconnect" at once, its return "Device Connect", a
  device gone (9 s), stuck in a mode, a crash or vJoy failing "Critical Stop", another profile "Notification".
  "Critical Stop" also for `run` stopping by itself, a device missing (3 s after the start, and each time the
  game comes to the front: `RED FLAG: … isn't online`), a device to confirm or hidden by HidHide, keys blocked
  by an admin game.
  The same sound doesn't play twice within 3 s. The same line repeated within 5 s is rewritten with `(×2)`,
  `(×3)`… (the session log keeps every one). Turn sounds off in `settings.toml` (below).
- **Even a crash is heard**: `run` starts a second `SideStick.exe` (`notifier`, no window: you'll see two in
  Task Manager). If `run` dies (a crash, killed in Task Manager, its window closed) while the game is in front,
  that one plays "Critical Stop", then ends. To try it: `run --panic-after 5` with the game in front.

### `gui`: the window (early)

```
cargo run -p sidestick-app -- gui
```
**One app per PC** (EDGE_CASES E4): a second launch (either build) brings the running
one's window to the front, out of the tray too, and ends: to compare the builds, quit one (the dot's Quit) first.
Opens **home**, as in `docs/gui/home-review-fixes.html`:
- **Profile**: the picker (while Off: the profile switching on starts with; while on, the one in use, following
  the game in front), **+ New** (an empty profile, named, in the profiles folder), and top right **the switch**:
  a toggle, green with its knob right when on, half way with a spinner in the status bar while switching; the
  word beside it says the state, the hover says what a click does. Under it, the **Games** line: each linked game
  as its exe name and the builds found on the fixed drives ("StarCitizen.exe (LIVE, PTU)"); a click on **Games**
  opens the Games dialog, below. On the actions page, the gear by "Modes" opens the **mode tree editor**, floating over it (Done or Escape
  closes it): the tree top
  down, Default at the root; a click selects a mode, its **+** buttons (on the selected or hovered mode) add a mode
  beside it or under it (named "New mode", the name field open at once); **drag** a mode onto another to change its
  parent (asked first; the drop target lights green only where it may go). The side panel: parent, "Changes N inputs
  on M devices", "Switched by N inputs", **LED layer** (that mode's LED colors, below), Rename, Make start mode, the color swatches and
  **Delete…** ("Combat has:" what goes with it, which modes move up, "Are you sure?"). Every edit saves, Ctrl+Z
  undoes it. In the picker, the selected profile's background spans its whole line, archive and delete included.
- **The LED canvas, a device's setup**: **Set up LEDs** on a device's card (every Virpil device) opens it on that
  device, floating over home (Done, Escape or "← Home" close it); the left column lists the profile's devices with
  LEDs. A device's canvas starts empty with "Not placed (54)" under
  it: **Find my LEDs** lights 7 addresses at a time on the device (red, green, blue, yellow, cyan, magenta, white;
  the rest off), the same 7 squares above the canvas: drag the ones you see onto the canvas where they sit, Next,
  then Done (the device gets its own colors back, or the engine's while On). A **click** on a square blinks that
  LED white for 6 s; Ctrl+click or a box on the empty canvas selects several; drag moves the selection (snapped to
  the grid, refused onto another LED); **Group** names them (a dashed frame; its name drags the group, a click opens
  its panel: Rename, Delete… with what uses it, in every profile). The side panel names an LED (its address in gray
  beside) and gives it **the device's own color** (the color picker: 10 colors, a row per brightness, Clear),
  shown under every profile and mode; a group's panel the same for its LEDs. "Back to Not placed", or drag a square
  onto the tray. **Places, names, the device's groups and own colors are the device's** (in `bindings.toml`), the
  same in every profile. Every edit saves; Ctrl+Z undoes the canvas's edits in order while it's open, a group's
  delete included (what used it, the LED presets and app signals naming it come back; closed, Ctrl+Z on home still
  brings all of it back, G19). **This device has no LEDs** (header, beside Find my LEDs): the canvas then just says
  so, with "It has LEDs after all" to take it back. Until a device's LEDs are set up (an LED placed or named, or "no
  LEDs"), its card shows a yellow **LEDs not set up yet** in its bottom band. The app signals: below.
- **A mode's LED colors**: the mode tree editor's **LED layer** opens the canvas through that mode (the location bar
  names the profile and the mode). Places and names read-only; click LEDs or a group's name, pick a color (Clear:
  what's under shows). Full squares are set here, muted ones come from below ("from Default", "from the device's
  setup"). A small blue dot: a live button uses that LED in this mode and keeps it ("Shown by Button 5 here"); the
  mode paints only the others. Devices without an LED setup grayed ("Set up LEDs" opens it, "← Back"), devices
  with "no LEDs" not listed. **The profile's own copy of a device's groups** is made here ("Make this profile's own
  copy") and dropped here ("Use the device's groups", asked first when the copy has groups the device hasn't).
  While On, a color picked shows on the device at once.
- **An LED group the device doesn't have** (G11: a profile from another PC, a group gone): an orange finding in the
  profile's list, each stack naming one a link, then each mode whose colors name one; Switch on still works.
- **The stack's LED action**: **+ Add → LED** on a button's or a zone's stack (one per stack, above the mode switch;
  grayed with a word when the stack has one or no device is set up). It starts green on the input's device's first
  placed LED, "On each press" (on a game's state, "While held"), its editor open (Cancel takes it out). The editor: a list of steps, top to bottom; a
  step's LED chips open a small picture of the device under it (a device switcher, click an LED or a group's name),
  its look opens the picker (Solid, **Slow 1 s** or **Fast 0.4 s** blink, the seconds as in Settings, Default times: its dark half shows what's under); **+ Step
  (LEDs · wait)**; drag a step by any empty part, right click: Move up, Move down, Delete. **Press**: **On each press**
  (plays to its end even if let go, its last look stays until the next press) or **While held** (released: what's
  under). Tick **Press again** for a toggle: each press plays the other list (empty: what's under shows). **▶ Show on
  the device** on each card plays that list once, its last look 3 s, Off or On. In the stack, one "LEDs" card (the
  preset's name, "· toggle") with a swatch per list. What to expect on the device: within a few ms of the press; an
  input already pressed (or a lever already in its zone) when you switch on, at a profile switch, after a live edit
  or a device back shows its list's **end** at once (the gear lever down: green, no blink); a mode entered while held
  shows nothing until the next press.
- **LED presets** (in the LED editor, as curve presets): **Save as preset** names it (a file in
  `profiles\presets\leds\`), **Load preset** picks one in any profile; linked, the steps are grayed: **Edit for all N
  buttons** (every profile follows; the editor's own Ctrl+Z until it closes) or **Detach**. Rename and delete in
  Load preset's list; a deleted one goes to `presets\leds\deleted\`, each button keeping an orange "copied from deleted
  preset" copy. A preset missing (a profile from another PC): an orange finding, the button's LEDs dark, Switch on
  still works.
- **App signals**: **F3**, or the cog at the top right, then the **App signals** tab. A list
  (today "Inputs held": by default **All LEDs**, medium orange, slow blink over what each LED shows, while inputs are held), each
  opening the LED editor trimmed (no Press again, no presets; **Reset to default**). Changes apply at once, Cancel
  puts them all back. An edited one is a file in `profiles\presets\signals\`. What to expect: Ctrl+Shift+A while On,
  every placed LED blinks orange over everything (Find my LEDs too); let go, each LED shows what it would show now.
- **A card per bound device**: name in its color, the vJoy devices it drives (top right, discreet), brand,
  "optional" if the profile says so, its state · used / unused, its controls. The card follows the device:
  "offline" in orange during a short dropout (while on), and a device the profile uses that's missing (Off) or
  gone past 9 s (on) looks like an unused one (dashed gray, grayed text) with its warning in red: "⚠ Not found →
  plugged in?" / "⚠ Gone for 9 s: is it plugged in?". Each card has a quiet **…** bottom right (profile edits only while Off): **Add to profile** on an unused
  device (adds a `[[device]]`; the app rewrites the file its own way, so the file as it was before is kept as
  `<profile>.toml.bak`, the older ones as `.bak2` … `.bak10`, as `link` and `passthrough` do), **Remove from
  profile** on a used one: its stacks (every mode, its zones) go to `<profile>.parked` next to the profile (backed
  up the same way), the card turns unused and says "7 stacks parked on …" and how often the profile still reads
  it (conditions elsewhere: off while it's out). When conditions elsewhere read its zones, it **asks first** in
  red, listing them: **Remove anyway** breaks them (they read as off until it's back) or Cancel (P16). **Add to profile** on a parked device asks "bring back its 7 parked
  stacks?" (**Bring back** / **Add without them** / Cancel), naming a mode or macro that comes back with them. "Add without them" also takes out the axes made
  from its buttons (P25), the question says which and what they moved; Ctrl+Z undoes it
  (P17) and asking per input that got a new stack meanwhile.
- **A click on a used card** opens the **device view** (an unused card: add it first, with its "…"): "← Home" goes back, the switch stays top
  right ("Switch on" from there goes home). The location bar ("Combat › WarBRD › X axis", mode and device in
  their colors); on the left the **mode tree** (always open; the "···" on the right of "Modes" opens the mode tree editor over the view; a
  click on a mode looks through it; while On the view follows the devices' modes, a mode clicked holding until the next
  switch, and the modes active in the engine get a background in their color, the one looked through the outline);
  beside it, with an add-on in the profile, the **Game states** tab (the game state layer: a config per aircraft or seat, "a game state" on screen;
  DESIGN.md "The game state layer, as built"): each with its first entry under its name, a click looks through it
  (that game state over Default), while On the one the game picked gets the background; its gear opens the **Game
  states editor** (drag one onto another to change the priority, "+ New game state", Used for with a pen per entry
  opening the conditions editor, the add-ons' states only; "+ Add…" grayed with no add-on installed); and the
  **devices** (the profile's; a click opens another); in the
  middle the device's **inputs** with a one-line summary ("X axis: vJoy 1 X + curve + 2 zones"), grayed when it
  comes from a mode up the tree; on the right the selected input's **stack**: a line in the color of the mode it
  comes from ("from Default" when it isn't the one you look through), the input's name ("with conditions" on the
  right if it has stack conditions), each output then how it's driven (quieter, `… with conditions`), its zones
  indented with their own outputs, the mode switch at the bottom under a dashed line, and a footnote when an
  output is driven by another input too.
  **A stack from another mode** (Off): hovering it dims it and shows three buttons: **Edit** (look at it in
  its own mode), **Copy** (this mode gets its own copy: it's no longer grayed), **New** (an empty stack here: the
  input "does nothing here" in this mode and the ones below it). Copy and New save the profile (backed up as
  any edit) and **Ctrl+Z** undoes them. The first hover brings a tip.
  **Press to find** (Off or On, the main window or the live output focused): press a button, push a hat or
  move an axis about 15 % on a device of the profile, and its row lights up in the device's color for a moment
  (the device in the left column too; on home, its card); hold **Ctrl** while pressing to jump to it (from home or
  the live output, the device view opens on it). Nothing happens when neither window is focused.
  **Live output** (On): the `((•))` button right of the switch opens a window of its own with what the game gets:
  one card per vJoy device the profile drives (its driven axes as bars in %, vJoy's own number on hover; the
  buttons and hats pressed as chips) and a "Keyboard and mouse" card when the profile sends keys. Switched off, it
  grays out with every axis in the middle. Its cost while open shows in `run --stats` and the session log ("live
  output"); press to find's while On, as "press to find".
  **Hold inputs** (On, in game or in our window): **Ctrl+Shift+A** (the key where A sits: Ctrl+Shift+Q on AZERTY)
  and every axis stays where it is (buttons and hats stay live), with a short rising chirp and an orange "Inputs
  held: Ctrl+Shift+A to let go" in the header. Let go of the stick and edit: in a zone's "…" panel, **Edge here**
  moves the whole zone, its nearest edge on the held spot. The same combination again (or a click on the orange
  line): a falling chirp, the axes ease back to your hands. Switching off, a profile switch or the window to the
  tray let go by themselves. Registered with Windows only while On (a yellow toast says the combination, the session log
  "hold inputs: … registered"); works in Star Citizen too (read from the keys' state);
  another combination in `settings.toml` (`[gui] hold_key`), taken at the next switch-on; one another app has says
  so in orange.
  **Editing a stack** (first part; Off or On, the mode's own stacks only): **+ Add** at the end of
  the stack opens a menu of what fits the input (an axis: Single axis, Split axis, Zone → vJoy button (its other
  actions through + Add to zone); a merge is on the axis line's "…"; a button or a zone: vJoy button, Key, Mouse, Mode
  switch, LED, Macro). The target is picked for you: the vJoy device this
  device already drives, the same number if free (button 5 → vJoy button 5), else the lowest free one. A new zone
  lands as "Zone 1", 90-100 % (one-sided axis) or 80-100 % (centered). The **+** on an output's line adds one
  more action to it; **+ Add to zone** adds to a zone. **Right click** an action, a zone's heading or the mode
  switch: **Disable** / **Enable**, **Delete** (a zone takes its stack along; a condition reading it is then broken, listed by `check`). Each
  edit saves the profile and **Ctrl+Z** undoes it; a refused one says why above the columns.
  **A preset's condition, shared**: give a curve with a preset a condition ("Conditions…") and it becomes
  that preset's condition in the profile; the preset added after another axis's normal curve (its "+", then Load
  preset) takes it by itself. A linked curve's editor says "Conditional: Button 2 or Button 3 · same on 6 axes" in a yellow footnote; editing
  the condition from any of them changes all (one Ctrl+Z). A right click on the curve: **Use its own condition** (a
  copy, for that axis only) or, on a curve using the preset with no condition, **Same as the other N axes**. A linked curve with no
  live curve before it (its normal one deleted, disabled or moved after it) shows in yellow "centered unless … is
  held" with **Use no condition**, and the profile's list (Off and On) has it in yellow, a link to it.
  **A zone's range**: each zone starts with its range bar. Drag a handle to resize, the bar to move it;
  double-click a value to type it (Enter); a clicked handle moves 1 % per arrow key. It applies when you let go
  (one Ctrl+Z per drag). The small **…** right of the zone's title opens its panel over the left columns: the name
  (Enter to rename; "used by N conditions"), a bigger bar with the axis's other zones faint, **Done** (or Esc, or
  a click on the dark part). The first zone you can edit brings a tip.
  **Editing an action**: **double-click** a vJoy button, key, mouse or mode switch line, or right click →
  **Edit…**: an editor in the middle of the window, the rest darkened but that line. vJoy device and button; the
  keys as written in profiles (`LCtrl+F1`, Enter applies; a wrong name is refused and said); the mouse button;
  **How** (held, toggle, click on press / release / both) and **inverted**; **Which presses** (every, short, long);
  for a switch: for good / while held / from one press to the next / back to the one under, and to which mode.
  Each change applies at once (a dragged number once you let go), **Ctrl+Z** undoes it, **Done** (or Esc) closes.
  **The curve editor** (double-click an axis output's card or its pencil, "Curve → vJoy 1 X"): Range (centered or one-sided; grayed, "calibration"
  beside it, on a calibrated axis with no curve, deadzone or limit), Smoothing,
  the deadzones, the Curve (straight, soft center or **edit points**: only then the graph's points drag, double-click
  adds one; a straight or soft center graph only shows, and a drag does nothing), Inverted
  and the Output limit, the live "in … % → out … %" on the graph. **Its walk** (four steps) the first time it opens, before
  anything else; the **?** before Done shows it again. **Save as preset** / **Load preset**; linked, **Edit
  for all N axes** (every profile follows) or **Detach** (this axis keeps a copy, the preset stays as it is).
  **The conditions editor** ("Conditions…" in an action's right click or the stack heading's "…", or the
  zone panel's Conditions): **+ Condition** (or Ctrl + press an input) adds one: a button or hat held / not held, a zone on / off,
  a merge's zone; all or any must be true, Invert on each; "Now: …" says whether it's true at this moment.
  **Merge and Split** (Split: an axis's + Add; Merge: the "…" on its line): **Merge with another axis…** names the merge, records
  the second axis (Ctrl + move) and how they combine (One each way, The one pushed furthest); where it's merged its
  stack shows on both. **Split axis** cuts an axis into two parts on a bar (drag the yellow split point, the white
  ends trim), each part a curve of its own in the stack: the high one on the vJoy axis the whole axis drove (the low one when it
  was inverted), the other on a free one; the old output goes, with its curves. **Delete merge…** says what it breaks, Ctrl+Z puts it back.
  **Trim** (the **+** on an axis's output, beside Curve and Saturation): Ctrl + turn a knob to fill "Moved by"; the whole line moves with it and the
  live output shows the offset, a limit still holding. A knob that trims another axis already is refused, saying which. Its **Screen**
  part (a saturation's too, with a Loupedeck in the profile): "Show on" a key, which says "Trim +12 %", 0 % while a condition holds it back; a saturation preset's axes
  share one key. A Screen on the knob shows where the knob is. A profile with a "Both added" merge loads without it, both axes on their own stacks.
  **The macro editor** (+ Add → Macro on a button or a zone): **Add entry ›** (a list: a key, a mouse button, a vJoy button or
  a device button, whose stack runs as if pressed) and **Add wait**; drag a step onto another to hold that one while
  it runs; a faint time is the app's default (type one to make it the step's own). **On Button 5:** runs once or
  repeats every … until pressed again, while held or a number of times. **● Record** (Off only) turns your presses
  into steps; **▶ Try it** is a dry run, each step lighting up in its own time, nothing sent. Save as preset / Load
  preset and Detach, as for curves.
  **The cycle's editor** (+ Add → Cycle on a button, not a zone): its rows numbered, each sent by one press when you
  let go, row 1 again after the last; a click on a row's chip (or a double click on the row) picks its vJoy button,
  key or mouse button; **Add row ›** adds one (a vJoy button on a free number); drag to reorder. A new one
  starts empty: Done is gray until it has two rows, its hover says why, Cancel takes the cycle away.
  Its card reads "Cycle" then "21 → 22 → 23". The notes under the list say what a hold does: 0.6 s back to row 1, or
  "the long press takes it" when the button has a long-press action.
  **Set an axis to…** (+ Add on a button, with an axis moved by steps in the profile; DESIGN.md "Set an axis"): Ctrl + turn the knob fills "Axis", "Set to" says
  the place, -100 to 100 %, then which presses. A stick or a plain button is refused in orange, with why. The same under **Add row ›** › **Axis** in a
  cycle, a new row starting from the last one's axis and place. Expect, On: the knob's axis goes there at the press (a cycle's row: as you let go), its next click goes on
  from there. Delete the axis: the card stays, "No axis to set: it does nothing" in orange.
  **+ Add → Key / Mouse / Mode switch** adds one (F13, the middle button, a temporary switch to the first mode
  under this one) and opens its editor. Macro and LED: below. **The key editor** shows a keyboard (its labels in
  the layout Windows had when the app started, "Numpad and more ▸" for the rest): click up to three keys (a key
  and two modifiers or modifiers alone) or, while Off, press them on your keyboard and let go.
  **Set as default** (in the editor of an action just added): new ones of that kind then start with those
  settings (how, inverted, which presses; for a switch, how it switches) and skip the editor. Kept in
  `settings.toml`, `[gui.new_actions.<kind>]`: delete the section to be asked again.
  **Reordering**: when an output has two or more actions, drag one onto another of the same output: a
  blue line shows where it lands, it moves on release (Ctrl+Z puts it back). Only within one output: the order
  only matters there (the last one that runs wins).
- **Go / no-go** (while Off), in a box under the switch, on home and in the device view: switching on is refused,
  with the reasons, when vJoy is missing or none of the profile's devices is plugged in. A required device
  missing, a curve preset missing or a **broken condition** (one reading a zone or merge that's gone, C13) lets
  the switch work but **asks first** ("Switching on might not work as you
  expect:", then Switch on anyway or Cancel), every time. A missing preset or a broken condition lists where it's used:
  click one to go there; the list empties as you fix them. While On, an edit that breaks conditions runs and
  says so at once (a red "Conditions broken" notification). **Delete merge** lists the conditions it would break (red). An optional device missing is a warning. Devices are listed every 5 s
  while Off.
- **The status bar**: On / Off, the doctor line ("setup OK" / "setup needs your attention" / "setup broken: needs a
  fix", the doctor's light check; a click opens the doctor's window while Off), the vJoy devices, while On the numbers ("331 updates/s · think 0.03 ms · CPU 2.7 % · 212 MB",
  once a second; the tray dot's hover shows them too), and the bell: it opens the notifications column (newest
  first, repeats merged "×3"); a new notification shows as a toast bottom left for 6 s (information doesn't; a red
  flag stays until clicked; one toast per device story: "gone" replaces its "offline"). **The toasts stack**: the newest
  in front, up to 2 peeking out behind it; the mouse over them spreads them into a list (a click there dismisses one),
  away folds them back; their 6 s run only while the window is in front and the mouse isn't over them; past 3 waiting
  the oldest that aren't red go to the bell ("+2 in the bell" above the stack). The "offline" ones
  are waits: no clock until their device is back, so they stay until 30 s in view (the safety net), then their 6 s;
  the "back" ones are timed. **A wait changing in place** (DESIGN.md point 7): while On, pull a device's cable then plug it back:
  "offline" turns into "back after …" in the same place; left out past 9 s, it turns into the red "gone" there.
  The bell takes the color
  of the worst unread one. **Clear**, right of the column's title, removes the yellow, blue and gray ones; red
  and orange stay.
- **Ctrl + / Ctrl -** scale the window (Ctrl 0: back to normal), saved in `settings.toml` (`[gui] scale`).
- **The window's place**: centered on the main monitor at the first launch; moved, resized or maximized, it opens there
  again (`[gui] main_window`, saved as it closes; back to centered on a monitor unplugged since).
- **Tips** (tutorials): the first time the switch, the device cards (with an example problem), the bell and the
  "?" are on screen, a tip explains each, the rest of the window darkened. "Don't show this again" (ticked by
  default) saves it in `settings.toml` (`[gui] tips_seen`); **?** (bottom right) opens the **Tutorials** column
  (every tip, grouped by place, a blue dot on the ones not seen, "Show me in context"), **Reset all tutorials** at
  its bottom.
- **Pre-map** (home, beside the profile): puts each new device of the profile on a vJoy device, axes to axes,
  buttons to buttons, hats to hats ([DESIGN.md "Pre-map"](DESIGN.md#pre-map-vjoy-assignment--basic-remap)). Each
  device gets a vJoy device (you can pick another) or **Ignore**; a vJoy device can be marked Leave alone. Nothing is mapped
  until Do it; once done, Ctrl+Z on the home screen undoes it all. **Then the walk "After the pre-map"**: the first
  click into a device's actions page once it's done (Off), three tips: the view jumps to an axis (its output lit), then
  a button (its line lit), then the whole page; a device with no axis or no button skips that tip ("1 of 2"). It comes
  before the zone's and the modes' walks.
- **The Games dialog** (**Games** on home): the games linked to the profile (Unlink, Ctrl+Z brings it back) and
  **Add a game**: start the game, pick it in the list of what's running ("most likely" first); else **Browse for the
  exe…** or **⏺ Watch the launch…** for a game we can't guess (start it as usual, then Stop).
- **The tray**: a dot by the clock, always there (Off too), gray
  while Off, green while On, or the color of the worst problem (a stick pulled: orange, then red). The dot has a
  thread of its own: it keeps up with no window at all, and stays through a window crash. With `tray = true` in
  `settings.toml`'s `[gui]` (off for now), switching on **closes**
  the window (its memory freed: the footer's MB drops by about a third, ~200 to ~130 MB here); a click on the dot
  opens a new one in about a quarter of a second, where the last one was, the notifications kept; right-click:
  Open / Switch off (grayed while Off; opens the window on home) / Quit (switches off and ends the app, never asks).
  Open while the window is open brings it to the front. The "On and off" tip says so when the tray is on.
- **The quit question**: the window's ✕ (or Alt+F4, or the taskbar's "Close window") **while On or switching on**
  asks "Quit SideStick?": **Go to the tray** (the default, Enter: the window closes,
  the app stays On in the tray), **Quit** (switches off and ends) or **Cancel** (Escape too). **Off**, the ✕ quits
  at once. Minimize is a plain minimize. Windows shutting down or logging off never asks: the app switches off first
  (vJoy neutral, keys up, LEDs back).
- **Start in the tray**: `gui --start-in-tray` (or `start_in_tray = true` in `[gui]`, off for now): no window is
  made at all (no flash), just the dot (about 45 MB), and it switches on by itself (green dot). A window opens by
  itself only when switching on can't go ahead (a device missing: its reasons show) or the engine goes Off. Click
  the dot to open it.
  In the tray while On, an orange or red notification (pull a cable) opens a window **behind** everything, never
  taking the focus; in exclusive fullscreen it waits until you alt-tab out. Alt-tab: it's there, the bell colored.
  The engine stopping by itself opens it the same way; "Switch off" from the dot's menu opens it in front.
  Starting with Windows itself comes later, with the installer.
- **The window behind a game** (it can lag there): while one of our windows has the focus, it
  asks Windows for a high GPU priority (back to normal once the focus goes back to the game). If it still lags,
  `drawing = "dx12"` in `settings.toml`'s `[gui]` draws it on the card through DX12 instead of Vulkan; still lagging,
  `drawing = "cpu"` draws it with the processor (Windows' own software drawing,
  WARP) instead of the graphics card, read at launch; delete the line to go back. The session log says which.
  `gpu_priority = false` in the same `[gui]` never asks Windows for the priority (to try after a GPU crash; the
  window may lag behind the game again): the session log says "gpu priority: off". A lost GPU device now says why in the session log ("drawing: the GPU device was lost …").

Switching on runs the profiles as `run` does (vJoy: **Joystick Gremlin closed**); switching off and closing the
window put vJoy back to neutral and the LEDs back, as Ctrl+C does for `run` (the terminal says so). `--on`
switches on at once (if go / no-go allows it). Text: Windows' own Segoe UI.

**While On, edits apply at once** (On is live editing; there's no Live edit any more): an edit
in the GUI, or the profile saved by hand (Sublime), reaches the running engine within a second, what's on staying
on (a toggle stays on, the active modes stay, a curve change shows at once). Switching on from the editing view
stays there. An edit that drives a vJoy device not taken at switch-on isn't applied: a notification says so
(switch off and on). Ctrl+Z / Ctrl+Y undo / redo the GUI's edits, Off and On.
Seen on a real PC (release, 2026-11-08, ~330 updates/s): `run` alone 2.8 % of one core; `gui --on` on home 2.7 %,
minimized or hidden 2.2-2.6 %; update → vJoy 0.04 ms in every case (DESIGN.md GUI "Views and navigation" point
4). Memory ~210 MB (wgpu and the graphics driver) against ~20 MB for `run` (2026-11-04).

**The language** (English or French): the dropdown in the footer ("EN", left of About), or the picker on the opening words.
The window switches at once, the tray's menu within a second; saved as `[gui] language` in `settings.toml`. With
none saved, the app follows Windows' language (French Windows: French). Notices already in the bell stay in the
language they came in.

**Our own title bar** (the only layout; DESIGN.md "Our
own title bar"): no Windows frame, our strip on top: the name, then on the right the cog (Settings), "?" (Tutorials),
Report, the version (opens What's new) and smaller window buttons; drag it to move, double-click to maximize,
Windows' snapping works. The cog and "?" open one big overlay with three tabs: **Settings** (Startup, Your setup,
Add-ons, Drawing), **App signals** (their editor, with Hold inputs' key combination on the Inputs held row) and
**Tutorials**. F1, F2 and F3 open them; a click on the dark shade closes it. The doctor's footer keeps only the bug;
the window's footer the language and the bell. Resizing makes the inside shake a little, as it did with Windows'
frame (EDGE_CASES W1).

### `sounds`: hear the notification sounds

```
cargo run -p sidestick-app -- sounds
```
Plays each red flag's sound once, saying what it means. Also checks `%APPDATA%\SideStick\settings.toml`
(a mistake in it is printed, and `run` would stop on it). The file is optional; the example with every setting
is [docs/examples/settings.toml](examples/settings.toml):
```toml
format = 1

[notifications]
sound = true                 # false: no sound at all

[notifications.sounds]
profile_switched = false     # one kind off
```
A silent sound: Windows' sound scheme has none for that event (Control Panel, Sound, Sounds tab).

### `monitor`: live values

```
cargo run -p sidestick-app -- monitor
```
Every axis (with a gauge, `|` = center), the buttons held down and the hats, refreshed 20 times a second.
Move a stick or press a button to check the app reads it. Ctrl+C to stop. Read-only, safe any time.

Add `--vjoy` to also show the vJoy devices: that's how to see what the app (or Joystick Gremlin) sends them.
With nothing feeding them, their axes sit at the center.

### `record`: one device's raw reports (a dev tool)

```
cargo run -p sidestick-app -- record 3 --seconds 60
cargo run -p sidestick-app -- record WarBRD --seconds 60 -o target\warbrd-before.csv
```
Every HID report of one device, as Windows hands it over, changed or not, into a CSV (default:
`%APPDATA%\SideStick\recordings\record-<device>-<date>_<time>.csv`). The device: its number in `list`, or any part
of its label. For a WarBRD's spikes, say, or a Virpil firmware's before and after.
Read only, beside the app and VPC's software (each reader gets every report); vJoy's devices are refused. Ctrl+C ends
it early, the file kept.

Its file: a header with each axis's caps (`logical 0 .. 60000`), then one line per report: `us` (when it came, in
µs), `n` (its number), each axis raw then on -1 .. 1 (an empty cell: not in that report), the buttons down, its bytes
in hex. It ends with a line to check it by: `3442 reports in 10.0 s: 344 a second, median interval 2.00 ms, longest gap
18.01 ms, 0 % the same as the one before` (a WarBRD hands off, 2026-11-27: it reports when a value changes, its
sensors' noise making that every 2 ms). Times are arrival times: reports that waited in Windows' buffer come
together; the count is the truth.

To read a recording, from Git Bash: `awk -F, -f tools/record-spikes.awk <the csv>`: per axis its range at rest, how
many values it took, its biggest step from one report to the next, and its spikes (a jump over 3 % that comes back
within 8 reports, each shown with its values; `-v JUMP=0.05 -v K=4` to change them).

To replay a recording through live health's spike watch (DESIGN.md "Live health, its first case"), as the engine
would see it:
```
$env:SPIKE_REPLAY = "C:\path\to\the\recording.csv"; cargo test -p sidestick-core --test spike_replay -- --ignored --nocapture
```
Per axis, watched then filtered (every axis, a 2 ms tick): the spikes caught, dropped, got through and at an end, and
the biggest step the engine read. A WarBRD after its firmware update (2026-11-27): Ry 15 caught, 15 at an end;
filtered, all 15 dropped (one came back 4.002 ms later: the hold's 1 ms margin is for it), the biggest step read
0.6 %.

**At the finder's pace** (H20, Off): the same recording read every 8, 10, 12, 16 and 20 ms, from every start offset,
only Ry filtered. `SPIKE_INJECT=97` adds a one-report Ry spike every 97th report, for a recording in use that has none:
```
$env:SPIKE_REPLAY = "C:\path\to\the\recording.csv"; $env:SPIKE_INJECT = "97"; cargo test -p sidestick-core --test spike_replay -- --ignored --nocapture at_the_finders_pace
```
Per pace: Ry's blinks (a 30 % jump between two reads) raw and filtered, then the leaked touches and how many would
show (no real touch in the 1.5 s before: on Ry for the device view, on any axis for home). The 15 real glitches
(2026-11-28): filtered, none left at 8 to 16 ms, 4 blinks over the twenty offsets at 20 ms (likely the two glitches during
a bump at 36.9 s). Only the blinks and the "visible" columns count: "leaked touches" also counts a real touch the
hold moved one read later.

To trace the windows' frames (the main window starving while the live output gets input),
250 ms at a time in the session log, Off and On, any build:
```
$env:SIDESTICK_FRAME_TRACE = "1"; cargo run --release -p sidestick-app -- gui
```
Each line: `frames 250 ms: main 3 (ui 2.1 ms, after 14.0 ms) · live 21 (ui 30.4 ms, after 201.3 ms) · idle 2.2 ms`.
Per window, its frames, the time in our drawing code (`ui`) and from there to the thread's next frame (`after`: eframe
painting and presenting it, the present's wait under a game's GPU load, any idle under 100 ms); `idle`, the longer
waits. A main window starving: `main 0` or a few while `live` fills the 250 ms. At the end, what asked for each
window's frames (egui's repaint causes, `file:line` and how many times): `main asked by window.rs:588 ×8` is the
engine's wake for the live views, `window.rs:595` its wake for the live output (both on the main window: the live
output is drawn inside its frame, so `main` counts at least as many frames as `live`); a line of ours means one of our
`request_repaint`s. **What to expect** (a true 60 fps): while an input moves, ~15 frames per window in
each 250 ms line (60 a second); hands off, a frame or so per line (the window's look every 250 ms), none from the
engine. A line `hand-over from rest, live views: … moved 0.0040 (step 0.0020)` names what woke the GUI after half a
second without a hand-over (an axis past its step and by how much, else "not an axis"): hands off, none. A move ends with up to two more hand-overs, about 0.1 s and 1 s after it stops, the exact value (the settles). Read them with
`Select-String "frames" <the log>`.

To see live health's notice and the device's file without a spiky device (a dev build only, never a release one),
fake a spike on one axis of every watched device, one report at an end every 4 s:
```
$env:SIDESTICK_FAKE_SPIKES = "ry"; cargo run -p sidestick-app -- gui
```
Switch on: after ~12 s, an orange toast per device with that axis ("…: Ry sent 3 spikes this session"); a click opens
its file, the running session first in the history. Off, the file's switch can be set to "Filter spikes": the next
session drops them (no toast). Best on an APPDATA copy, as the faked sessions land in `health.toml`. Close that tab
afterwards, so the variable doesn't reach the next launch.

To try the game telemetry with no game (a dev build only), `run` starts the fake add-on: the hull a wave over 20 s
(0 to 100), the airspeed 0 to 300 knots and back over 30 s (a number: its zones in knots, margin 5), the gear cycling (`retracted`, `deploying`, `deployed`, `retracting`, 12 s a cycle), the seat (`pilot` 30
s, `standing` 10 s), a loading screen 3 s each minute. A profile reads it as `game = "fake"`:
```
$env:SIDESTICK_FAKE_GAME = "close-after=8"; cargo run -p sidestick-app -- run <a profile reading game = "fake"> --seconds 20
```
The profile needs to read it: only add-ons a loaded profile uses start. The session log says `game: Fake game
started` and `connected`, then `game: fake gone (Closed)` at 8 s (the game closed; it comes back 5 s later), a
`game (last minute)` line each minute, and `game: an add-on's output closed` at the stop. `die-after=5` instead (and
`--seconds 60`): the add-on crashes and is started again after 3, 6 and 15 s, one `RED FLAG: Fake game telemetry
lost (Silent)` during the 15 s wait, then `kept crashing (started again 3 times): stopped`. Any other word (`play`)
plays the script alone. Close that tab afterwards.

**Game commands** (output to the game, on an APPDATA copy): with the add-on in the profile (its card's ⊕ on home;
"+ Add" lists only the profile's add-ons), on a stick button, **+ Add › Fake game › Toggle
the lights** (on a stick axis, **+ Add › Zone › Fake game › Toggle the lights**: a new zone sending it as the stick
enters it) (its editor: **Sends** on press, on release or on press and release; **Which presses**), or by hand
`to = { game = "fake", command = "lights_toggle" }` (`send = "on-release"` or `"on-and-off"`). The fake game turns its `lights` on and off at each send (its device view: "Lights", `on` / `off`;
an LED on `{ game = "fake", state = "lights", is = "on" }` shows it). The session log says `game: Fake game: send
lights_toggle` at each press, `game: fake missing dropped: its game doesn't know it` for `command = "missing"` (the fake
says so at connect), `… dropped: not in its list` for a name it doesn't list, `… dropped: not connected` while it's
closed or silent, and in its minute line `N commands sent, M dropped`. Nothing goes out at Switch on with the button
already held.
**In MSFS**: **+ Add › MSFS ›** Gear, Flaps, Brakes, Lights, Autopilot (twelve commands); on the ground,
try the lights or the parking brake, never the gear. The add-on's own log (`msfs.log` in SideStick's logs folder) says
`asked: Send { key: "parking_brakes" }` at each press, and `SimConnect exception 7 at the map of <key>: unknown` at a
connect for one the sim doesn't know. A command sent while the sim is paused plays at the unpause.
**Game axes in MSFS** (on an APPDATA copy, a small plane on the ground, parking brake set): first the probe,
`msfs-telemetry.exe --send-check` with a flight loaded, SideStick Off: its part 6 sends the throttle, the ailerons and
the rudder from one end to the other in 5 steps and prints what the sim read (`sent -16383 → read …`), each put back
after (the throttle to idle). It settles each event's range and direction. (Its throttle part sends `AXIS_THROTTLE_SET`,
which the add-on doesn't use: it sends `THROTTLE_AXIS_SET_EX1`, tried with `--gentle`, below.) **Unbind the throttle in the sim first**, vJoy axes included. Then on a stick axis **+ Add › MSFS ›
Throttle** (Engines) or Ailerons, Elevator, Rudder (Flight controls), or by hand `to = { game = "msfs", game_axis = "throttle" }`. The sim's lever
follows the stick with no binding in the sim, our curve applied (the sim's sensitivity sliders not); **a stick mapped
straight acts as the sim's own binding would** (forward: nose down, the lever full). Switch Off: the throttle goes to
idle, the others center (the add-on's log: `SideStick gone: THROTTLE_AXIS_SET_EX1 to its rest`, a line each). The
sim restarted while On: the axes take their values again at its connect. An axis also bound in the sim to a vJoy axis:
the two fight (K10).
Through the add-ons folder (below), its `addon.toml` must be the new `LIST_FILE` (format 6, with its commands and
axes): an older copy lists none, and every command reads "not in its list". `run --stats` shows `commands N sent, M
dropped`.

**Game axes** (output to the game, its axes, on an APPDATA copy): on a stick axis, **+ Add › Fake game ›
Throttle** (an axis the profile already drives dimmed, its reason on hover, still free to pick: K10; the line "Fake game ·
Throttle"), or by hand `to = { game = "fake", game_axis = "throttle" }` (with any axis setting: `invert = true`, a
curve). The fake game says back where its throttle is as its value **"Throttle, as the game has it"** (`throttle-now`,
0 to 100: the stick at its low end 0, the middle 50; its device view shows it once something reads it, a zone on it
say). `run --stats` shows `axes N sent`: about one per moving axis per stepped update while the stick moves (fewer if the
fake falls behind: the slot keeps only the latest), nothing while it's still; the session log's minute line `N axis values
sent`. Not logged line by line. **Switch Off**: the axes glide to their rest over 150 ms, as vJoy's, and the session log says `game: Fake game: its axes
to their rest` (the fake exits without showing it; MSFS shows it). A profile switch to one
that doesn't drive it: it eases to idle and stays. `game_axis = "nope"` (not in its list): `game: axis nope of fake not
sent: not in its list`, once.

**An axis kept at a mode change** ([M20](EDGE_CASES.md#modes)): the recipe ["Keep rolling while I
strafe"](RECIPES.md#keep-rolling-while-i-strafe) on a profile copy, the live output window open: roll half way, hold the
mode's button: the roll stays where it was while the stick strafes. Let go: the roll follows the stick again, the strafe stays
where you left it. A condition turning false, the stick unplugged, a profile switch and Off still ease them to the middle. **A
game's axis is sent only once something has driven it**: a throttle or a mixture mapped only in a mode you haven't entered: the
game keeps its own at Switch on; the mode entered, it goes to the lever at once.

The same through the add-ons folder, as a real add-on starts: on an APPDATA copy, put the fake's list file (`LIST_FILE`
in `crates/app/src/fake_addon.rs`) in `addons\fake\addon.toml` beside a copy of the dev build named `fake-addon.exe`;
that copy runs as the fake, its script from `SIDESTICK_FAKE_GAME`. The log then says `game: add-on "Fake game" found:`
with its path.

In the window: with that folder and a profile listing `[[game]] name = "fake"`, `gui` shows the add-on's card
(Off: "not connected"; On: green "connected"); `die-after=5` and `gui --on` turn it red "Kept crashing → Start it again"
(click: it starts afresh); the doctor keeps only what it says Off. While On, problems at connect are a notification, a
turn of the add-on's toast: `wire=2` (or `wire=0`) says another wire version ("needs a newer SideStick", "too old"), a
name the profile reads that the fake doesn't have (`value = "hul"`) says "The profile reads 1 name Fake game telemetry
doesn't have", at connect or when that profile becomes the active one. Rename `fake-addon.exe` and launch Off:
"Can't start → Open the add-ons folder". A folder with an `addon.toml` claiming another signature: an orange row on the
doctor's Add-ons line ("isn't one of ours"), its **Delete it** moving the folder to the Recycle Bin. "Add-ons folder", under the cards, opens the folder.
While On, every device's page names the add-on on the location bar's right ("Fake game listening" in green while
it sends, "on hold" in gray during its loading screen, 3 s in every minute from 45 s, in orange with `close-after=10`
(the game closed) or a failure; the card's line on hover), before the game state in charge if the profile has game states ("Fake game listening ›
Landing"); Off, nothing.
The add-on's device view: a click on its card opens it, striped as the card, its values then its states'
values by name ("hull", "gear is deployed"). While On they show live where the profile uses them, as a stick's
inputs do (an axis's dot, a zone's bar, a condition lit): an input nothing reads shows nothing on its line (an add-on's entry is there to do something). A number is the exception, its value on its line ("232 kt"). A name its list doesn't have (`value = "hul"`) is grayed, tagged "not in its
list"; a profile reading a game with no add-on here shows its names tagged "not checked". A condition's **+ Condition**
lists the add-on with its **States**; a row reading a missing name is red. The cog's **Color…** and **Rename…** keep
the add-on's color and name in `bindings.toml` by its signature.
Zones on a game number (sketch `docs/gui/number-zone-editor.html`): on the fake's **Airspeed**, "+ Add › Zone ›
LED" makes a zone and opens its panel, "Above" focused; typed "250" (focus out or Enter), the result line says "On from
250 kt up. Off again below 245 kt."; Advanced shows "Hysteresis: 5 kt", the add-on's 5 faint in the field. While On the airspeed line
says "232 kt" and the zone's dot lights between 250 and 300 kt (its LED too). A zone typed in a unit the list doesn't
say (`unit = "km-per-hour"` on MSFS's airspeed) is orange, its panel saying "Use kt". With no add-on in the folder,
"Zone" is grayed on a number and its zones say "not checked". `check` prints them in their unit ("250 to open knots").
**The add-ons list** (Settings › Add-ons; sketch `docs/gui/addon-list.html`). Every build: a row per add-on with its version (a click opens its change
log), Remove (asks, then the Recycle Bin), "Add from a zip…". Add, Update and "Check for updates" ask our site and GitHub. Every way it can go, in a test build on the
practice server, on an APPDATA copy:
```
python tools/addons-practice.py <the folder with the signed list and its zips>
$env:SIDESTICK_ADDONS = 'http://127.0.0.1:8099/addons-1'; cargo run --release -p sidestick-app --features practice -- gui
```
http://127.0.0.1:8099/ in a browser picks how the next downloads go: as published, slow (time for Cancel), not ours, cut, refused.
The list is made and signed by `cargo run -p sidestick-sign --features practice -- list --key <folder> --practice http://127.0.0.1:8099/ --out <list> <zips>`
SideStick's own file, the same way from its release zip: `cargo run -p sidestick-sign --features practice -- app --key <folder> --practice http://127.0.0.1:8099/ --out <file> <zip>`
In a test build, `SIDESTICK_UPDATE=http://127.0.0.1:8099/sidestick-1` is where SideStick asks for its own newer version (the signed file and its zip in the
server's folder): the blue pill, its window, Update. The zip holds a test build too. Always on a copy of SideStick's folder and an APPDATA copy. No window:
`cargo test -p sidestick-app --features practice server_updates -- --ignored`, with an `APPDATA` of its own. The swap alone: `SideStick.exe update-from <zip>`.
`--new <file>` adds `[[new]]` entries, the add-ons a SideStick doesn't know yet (ours: `addons/new.toml`): last in the list after a check, with "Get SideStick…".
(`key <folder>` makes a throwaway key first: only the one in `addon_store.rs` is taken, `PRACTICE_KEY`: put your key's public half there). All of it at once, no window:
`cargo test -p sidestick-app --features practice practice_server -- --ignored`, with `SIDESTICK_ADDONS` set and the server up.
**Add from a zip…** (Settings › Add-ons, Off; sketch `docs/gui/addon-install.html`), on an APPDATA copy: pick an
add-on's zip (the add-on's own repo makes it; its `addon.toml` at the zip's root or in one folder). The dialog says Add,
Update, "You already have", "Go back to" or why not; once clicked the folder is in `addons\msfs`, the old one in the
Recycle Bin, a green notification, the version on its row (in the session log's "found" line and the report too).
A copy of the folder beside it: "You have it twice". `SideStick`'s own zip: "This is SideStick itself". On: grayed.
A file of the folder open elsewhere: "Add-on not put in place", nothing changed.
"Can't find SimConnect" with the fake (no MSFS touched): `SIDESTICK_FAKE_GAME = "needs"` and the folder's `addon.toml` with
the fake's `[needs]` (`file = "fake.dll"`, `name = "fake.dll"`). Its card is red, "Can't find fake.dll → Find it…", and
the session log says `can't find the file it needs`, no restart and no crash counted. **Find it…** opens a picker on
`fake.dll` (any file so named will do: an empty one in the APPDATA copy); picked, `bindings.toml` keeps it as `needs = …`
in the add-on's `[[addon]]`, the fake starts again with `--needs <path>` and connects. A file with another name: refused.
`SIDESTICK_FAKE_GAME = "wont-load"` instead: the picked file is there but refused, "Can't load fake.dll → Find it…", and
each pick that doesn't work says so again (a notification). **At profile load**: each real try is kept in
`bindings.toml` (`last = "found"`, `"cant-find"` or `"cant-load"`); Off, the card says it in orange ("Couldn't find
fake.dll last time → Find it…") and so does the doctor's Add-ons line (Switch on asks first). Rename the picked file
away and wait up to 30 s (or relaunch): "The fake.dll you pointed at is gone → Find it…". A pick clears `last`.
Mark the game `optional = true` in the profile: the same warnings in gray, and Switch on asks nothing. An add-on that
connects while its pick is gone forgets the pick (`needs` leaves `bindings.toml`).
The real add-on, by hand: `msfs-telemetry.exe --needs <absolute path to SimConnect.dll>` loads the sim's own DLL first,
that one only when the sim's won't load (a relative path: refused, exit code 2); none there: exit code 3; one there
that won't load: exit code 4.

**"Type a name"** (sketch `docs/gui/typed-name-form.html`): this PC's names of the user's are kept in
`bindings.toml` under the add-on's `[[addon]]`, and a profile reads them by their name. **The form**: on the fake's
device view (its card's click), under its own inputs, **"Your readings"**: a name with values is a heading with its words
under it, a range or a number one line; each with a quiet pen (the form on it) and bin. **"+ Add…"** at the bottom opens
the form: the name (the add-on's example faint in it), "Reads as" (A number, Values, A range), Advanced for the unit.
Off, the name says "Checked when Fake game runs"; On, a pause after typing (or leaving the field) asks the game:
`L:FAKE_LEVER` says "Now: 0", then "Now: 1.5" as it moves; `L:NOPE` "Fake game doesn't know this name" in orange; a
`Z:` name "Now: 0" with the add-on's gray hint under it. Values: **Add row ›** takes the reading now (On), so two rows
at 0 on a `Z:` name are refused with "Both read 0. Did the lever move? Check the name." The result line says what it
makes or the first thing wrong (orange), Add grayed; **Enter** is Add when Add can go, the first **Escape** puts a
field's text back, a second is Cancel. **Save** (the pen's) renames the name and its words in every profile reading it
and in their parked stacks: one Ctrl+Z on home puts it all back. Add, "Add it" and the bins are one Ctrl+Z on home each
(Ctrl+Y again). The bin asks first when a profile reads the name
("L:FAKE_LEVER is read by Typed test. Remove it?"), else removes it at once; the profiles reading it show it missing.
A name the game doesn't know is orange on its line (while On); a profile's own copy of a name this PC lacks is orange
"Only in this profile", with **Add it**. A table that can't be read is an orange line, "Can't read L:A|B: see
bindings.toml", the bin only (tester builds). At 64 names "+ Add…" grays. The names by hand, on an APPDATA copy
(`[[addon]]` needs its `signature` and `color`, already there once the add-on's card was shown):
```
[[addon.typed]]
name = "L:FAKE_LEVER"
values = [{ at = 0, is = "Up" }, { at = 1, is = "Off" }, { at = 2, is = "Down" }]

[[addon.typed]]
name = "L:NOPE"
```
and a profile reading `from = { game = "fake", state = "L:FAKE_LEVER", is = "Down" }`. The fake knows three names:
`L:FAKE_LEVER` (0 for 4 s, moving 1 s, 1 for 3 s, moving 1 s, 2 for 3 s), `L:FAKE_SHIELD` (0 to 1 over 25 s: a
`range = [0, 1]` reads 0 to 100 %), `FAKE N1` (0 to 100 over 15 s, a plain number); any other is unknown. While On the
session log says `game: Fake game: watch typed-1 L:FAKE_LEVER|` at the add-on's start, and again for a name added to
`bindings.toml` while On (no restart); the device view lists them after the add-on's own, each part A to Z by name (a state's word isn't lit there: an LED on
"L:FAKE_LEVER is Down" shows it, on about 3 s of every 12); `game: fake doesn't know L:NOPE` once. A table it can't read (a `range` and `values`
both, a word over 32 characters) is skipped, the others still read: `game: a name of the user's skipped: …`, and the
fix taken while On. A skipped table is kept: SideStick's next save of `bindings.toml` (a device bound on sight, a new add-on's color)
writes it back after the names read, its content as typed (its comments and spacing aside); a wrong shape too (`name = 5`), the rest still read. A file that isn't TOML at all keeps the names as they were: `game: bindings.toml unreadable`.
A saved profile carries what it reads in a `[[typed]]` table (`game = "fake"`).
On MSFS the add-on reads any SimConnect name the same way. **The probe** checks one by hand, MSFS running:
`msfs-telemetry.exe --probe --try "L:XMLVAR_YokeHidden1" --try "GEAR HANDLE POSITON|percent over 100"` prints each
name's value as it changes, or the sim's exception naming it ("the define of …"); the unit after a `|` (`number` when
none).
**The controls catalogue** (IDEAS.md "The controls catalogue"; the sketch `docs/gui/controls-catalogue.html`): with
the fake (`SIDESTICK_FAKE_GAME`, a dev build) or MSFS's own files, Off is enough to try the window. **The book** on the
add-on's card or **+ Add** › **Fake game** › **Manage catalogue…** (the same from an action's editor, a macro step or a
cycle row, where nothing lands by itself). **Add a control…**: the add-on's list beside yours, a click adds (striped until
the window closes), one there is ticked, a value grayed, `+ Add "MY_OWN" as typed` for a name it hasn't. **Select
multiple**, **Move to…**, **Remove** (asks when something uses one, naming the inputs). A click on a control: how it acts;
one typed by hand has **Rename** (every button follows, an open editor too). **Ctrl+Z** in the window stops at its
opening. On, a name typed by hand is asked of the game: `MY_OWN` turns orange with the fake (it knows
`FAKE_LIGHTS_TOGGLE` and `FAKE_TRIM_UP`). `bindings.toml`: `[[addon.typed]]` with `sends = "event"` (and `mark`),
`[addon.placed]` (each control's category), `[[addon.category]]`, `removed`; the profile: `to = { game = "fake", name =
"FAKE_LIGHTS_TOGGLE" }` and its `[[typed]]` copy. The session log: `game: Fake game: map typed-1 FAKE_LIGHTS_TOGGLE` when
a profile sending it comes (at the add-on's start, a switch, an edit): only what the running profile sends is named to the
game, an old key too (`lights_toggle` goes out as `send typed-1`). A control removed keeps working on its buttons, as do a
shared profile's this PC never had: their editor offers **Add to my catalogue**. With MSFS, format 10: its exe,
`addon.toml` and `catalogue.toml` (test on an APPDATA copy).
**Held commands and commands in macros and cycles** (IDEAS.md "Held commands: the planning pass"): with the
fake (`SIDESTICK_FAKE_GAME`, a dev build), a stick's button › **+ Add** › **Fake game** › **Boost** (holdable): its editor
says "Held: starts on press, stops on release", no "Sends"; its line "held". On: the fake's page shows Boost "on" while the
button is held, "off" at the release. **Trim up** (while held): the fake's "Trim, as the game
has it" climbs one step every 100 ms while held, and freezes during the fake's loading (45 to 48 s of each minute) even
with the button down. A button held at Switch on starts nothing until it's pressed again. **A macro**: "Add entry ›" › the add-on › a command (only the profile's add-ons);
the step's card, titled "MSFS", has the command and its setting (its kind isn't changed there: another step); "Sent once, at its step's
start" or "Held for its step" under the list. **A cycle**: "Add row ›" › the add-on › a command (one-shots only); a held one
left in a row (a hand-written file) says in orange that it plays as a tap. **How it acts** in the catalogue
(Once per press or Repeated while held; "Held" only for a game that takes it), saved as `mark = "…"` in `[[addon.typed]]`. With MSFS (format 10: its exe and `addon.toml`,
on an APPDATA copy), **Brakes** holds both brakes full from the press to the release, set again when a flight loads, **Elevator trim up** and **down** trim while held
and not while paused.
**Value commands** (IDEAS.md "Value commands"), on an APPDATA copy with the fake (`SIDESTICK_FAKE_GAME`, a dev build) in the profile. **In the window**: a stick's
button › **+ Add** › **Fake game** › `FAKE_BRAKE_SET`: its editor starts on "Hold at" 100 %, "Set to" beside it; its card says "hold at 100 %". The others come from
**Manage catalogue…** › **Add a control…** (a value has a button's and an axis's icon, a click on one of yours says what it takes): `FAKE_HEADING_SET` "Step" Up or Down with "Wrap
around", `FAKE_FLAPS_SET` "Set to" only, `FAKE_BEACON_LIGHTS_SET` On or Off. The number is dragged or typed (a point for the decimals), taken once the field is left. The same line in
a macro's step ("Add entry ›" ›) and a cycle's row ("Add row ›" › **Fake game** › its categories), no "Hold at" there; a cycle's next row on the same control starts with the last one's number. On an axis, **+ Add** › **Fake game** lists them
too, the beacon aside. **By hand**, on six buttons:

```toml
to = { game = "fake", name = "FAKE_FLAPS_SET", set = 33 }                  # "Flaps, as the game has them": 33, it stays
to = { game = "fake", name = "FAKE_BRAKE_SET", hold = 60 }                 # "Brake": 60 while held, 0 at the release
to = { game = "fake", name = "FAKE_BRAKE_SET", hold = 100 }                # both held: the last pressed, the other again at its release
to = { game = "fake", name = "FAKE_HEADING_SET", step = -5, wrap = true }  # "Heading": 355 from 0; held, 0.4 s then 10 a second
to = { game = "fake", name = "FAKE_AILERON_TRIM_SET", step = 0.2 }         # "Aileron trim": it stops at 100
to = { game = "fake", name = "FAKE_BEACON_LIGHTS_SET", set = 1 }           # "Beacon": 1
```

The session log says each line (`game: Fake game: put flaps 33`, `start brake 60`, `step heading -5 wrap`). A name with no number, or
`step` on the brake (its add-on doesn't offer it), sends nothing: orange on its card, a click on a choice in its editor mends it. On a stick axis, `to = { game = "fake", game_axis = "FAKE_BRAKE_SET" }`: the brake
follows it, a button's hold wins while held, the axis takes back. The heading's step on an axis zone repeats until the axis leaves it. During the fake's loading (45 to 48 s of each minute) a step is dropped. In the
catalogue's "Add a control…", `AXIS_FAKE_FLAPS_SET` and `FAKE_MIXTURE_SET` are the user's own to set up (below).

**The user's own values** (format 11, IDEAS.md "The user's own values"), on an APPDATA copy with the fake: any name does but one with `NOPE` in it. **In the window**: a
button's **+ Add** › **Fake game** › **Manage catalogue…** › **Add a control…** › `FAKE_MIXTURE_SET` (or type `L:FAKE_DIAL`): it lands with its settings open, already "A button" ("An axis"
from an axis's menu). An axis needs its lowest and highest, orange until typed; its row says "to set up" or "an end missing" and no menu offers it before it's ready. "Try it" › "Send" while On:
"Your own value, as the game has it" shows the number. Off, or with no Fake game in the profile, it's grayed and says why. On a button, "Hold at" has "Let go, then" under it. 0.5 on an event is
refused as it's typed. By hand, in the
profile (its copy; this PC's own are `[[addon.value]]` in `bindings.toml`, the same without `game`):

```toml
[[value]]
game = "fake"
name = "L:FAKE_DIAL"
for = "axis"            # or "button", with nothing more
range = [0, 200]
rest = 50

# on buttons, then on an axis
to = { game = "fake", name = "L:FAKE_DIAL", set = 0.5 }          # "Your own value, as the game has it": 0.5
to = { game = "fake", name = "L:FAKE_DIAL", hold = 9, then = 2 } # 9 while held, 2 at the release (50 without `then`)
to = { game = "fake", game_axis = "L:FAKE_DIAL" }                # 0 to 200 over the travel, 50 at Off
```

The session log says `value typed-1 L:FAKE_DIAL`, `ends typed-1 0 200 50`, then `put`, `start typed-1 9 2`, `stop`. The same name typed in "+ Add…" reads back what was sent. An event (no
`L:`) with a decimal sends nothing. In MSFS: the add-on's exe **and** its `addon.toml`, format 11; its log says `sent: COWLFLAP1_SET 8192`.

**Value commands in MSFS** (in the window as above, or by hand, on an APPDATA copy; the add-on's exe **and** its `addon.toml`, format 10): with
`[[game]] name = "msfs"` in the profile, on a button:

```toml
to = { game = "msfs", name = "FLAPS_SET", set = 33 }                          # in % of the handle, it stays
to = { game = "msfs", name = "AXIS_LEFT_BRAKE_SET", hold = 60 }               # and one for the right; 60 % of the pedal, not of the braking
to = { game = "msfs", name = "ELEVATOR_TRIM_SET", step = 0.2 }                # -0.2 the other way; held, 0.4 s then 10 a second
to = { game = "msfs", name = "HEADING_BUG_SET", step = 5, wrap = true }       # 355 then 0
to = { game = "msfs", name = "LANDING_LIGHTS_SET", set = 1 }                  # 0: off
```

And on an axis `to = { game = "msfs", game_axis = "ELEVATOR_TRIM_SET" }`. The list with its units and ends: the add-on's `addon.toml`, `[[value_command]]`. Its log says each button's number as the sim gets it (`sent: FLAPS_SET 5406`), where a step goes (`step heading_bug_set: to 5.000`) or why it was
dropped (`Quiet`: paused; `NoReading`; `Held`), and at Off `SideStick gone: FLAPS_SET to its rest`. With an axis and a button on one value: the button's number stays until the axis
moves by 2 % of its travel; a hold wins until it's let go. The add-on killed while a brake is held (Task Manager, `msfs-telemetry.exe`), the button let go meanwhile: the brake is let go
once it's back (3 s), the session log saying `was held when its add-on died: let go now`.
**The throttles of two modes** (K16): the general throttle on a lever in one mode, `THROTTLE1_AXIS_SET_EX1` and `THROTTLE2_AXIS_SET_EX1` in another: a lever up, change mode, both ways: the engines stay up. The
add-on's log says `asked: Free { key: "throttle" }` at the change, with no way down to idle before it.

**The waits on the game** (IDEAS.md "The waits on the game"): with the fake (`SIDESTICK_FAKE_GAME`, a dev build;
its gear retracted 4 s, deploying 2 s, deployed 4 s, retracting 2 s, again; "quiet loading" 45 to 48 s of each minute),
on an APPDATA copy. A stick's button, a macro: vJoy 1 button 1, **Add wait**, vJoy 1
button 2. The wait row's **link** (two linked ovals at its end, only with an add-on in the profile) › **Fake game** › **Gear** › **deployed**: the row
reads "until Gear is deployed or 3000 ms" (the link lit). On: pressed while the gear is retracted, button 2 comes the moment
it's deployed (up to 6 s: longer than the 3 s), at once if it's deployed already. Pressed during the loading (45 s):
it waits for the loading's end. `SIDESTICK_FAKE_GAME = "die-after=20"`: pressed after the fake died, button 2 after 3 s (a
plain wait). The link's menu: "Wait until it's not" (ticked before a pick too, the menu staying open) ("until Gear is not deployed"), "Unlink: a plain wait". A wait on a
value nobody reaches (a zone "Very fast" above 400 kt on the airspeed, the fake tops at 300: **Zones** in the menu): the
button pressed again starts the macro anew (Q12); with the fake dead it does nothing, a plain wait; with "repeats" (toggled), pressed again it stops. **A mode change** (Q12): the same macro on a button that has another action in a mode (a second stack in that mode, say vJoy 1 button 3), pressed so it waits, then that mode switched on: the macro ends (`waiting 0` in `run --stats`), nothing after its wait comes, the button now gives button 3; on a button the mode has nothing for, it keeps waiting. A macro repeating (toggled) stops after its run when a "while held" mode is let go (Q6). In a "held while"
group the row reads "held until …": the group's key stays held while it waits. **An LED list** (an LED action's, a Screen's light, a
condition's, an app signal's) has no link, a time only; a file from 0.9.2 that has one there keeps its time, a plain wait.
`run --stats` shows `waiting 1` while a macro stands at its wait. Removing the add-on from the profile (its card's
"Remove from profile") lists the waiting button as a place (P23).
**The MSFS add-on's own tools** (the measuring probe, the radio check, the throttles, the names probe…) are in [its repo](https://github.com/sidestick-gremlin/sidestick-msfs/blob/main/docs/COMMANDS.md).
**The catalogue** (IDEAS.md "The add-on's catalogue"): with `catalogue.toml` in the add-on's folder (beside
`addon.toml`; the zip has it), the form's name field suggests. Off is enough, no sim needed: the MSFS card › **+ Add…**:
the field empty, a list drops under it with the SDK's 14 categories ("Brake/Landing Gear · 75 names", an ⓘ opening its
page on the SDK's site); a click browses one, "‹ All categories" back. Typing searches anywhere in the name ("gear"
finds `GEAR HANDLE POSITION` first, `IS GEAR RETRACTABLE` further down), each with its category and unit; a picked
yes/no fills the unit `bool` (Advanced open) and Values with No at 0 and Yes at 1, a numbered one (`GENERAL ENG RPM:n`)
fills `:1` and a hint to change the number; a name not in the list says it's taken as typed (`L:…`). Escape or Enter
closes the list first, the next one acts as before; a click outside it closes it. The pen on one of your names opens
the list only at a key, and a pick there keeps its values. No `catalogue.toml` (the fake): a plain field.

To see "Modes, the tree"'s last tip name devices whose LEDs we don't know yet (a dev build only), with no such device
plugged in:
```
$env:SIDESTICK_FAKE_UNKNOWN_LEDS = "1"; cargo run -p sidestick-app -- gui
```
Every device of the profile without LEDs we drive (not a Virpil, not a DualSense) counts as unknown: open the mode tree
editor, its walk's fourth tip names them with "Send us a report and we'll add them" (the report's dialog). Nothing is
written. Close that tab afterwards.

### `identify`: which vJoy device is which

```
cargo run -p sidestick-app -- identify 3
```
Takes vJoy device 3, moves its X axis slowly back and forth and blinks its button 1, until Ctrl+C. Then the
device goes back to neutral and is released. Use it in a game's binding screen to see which "vJoy" is which, or
watch it in a second terminal with `monitor --vjoy` (the device with 127 buttons moves).

- `--axis rz` moves another axis, `--button 5` blinks another button.
- `--seconds 10` stops by itself.
- Writes to vJoy: **Joystick Gremlin must be closed** (or at least not holding that vJoy device). If it is
  holding it, `identify` says so and changes nothing.
- vJoy restarted while it runs (vJoyConf, the driver disabled and enabled): it says `vJoy device 3 stopped taking
  our values`, then `taken again after N ms` and moves on (the same as `run` and the GUI, in their session log).

### `led`: the LEDs of your Virpil devices

```
cargo run -p sidestick-app -- led list
cargo run -p sidestick-app -- led identify 1 onboard:1
cargo run -p sidestick-app -- led set 1 onboard:3 red
cargo run -p sidestick-app -- led reset 1
```
In the app, **Set up LEDs** does the same and more (Find my LEDs, the device's own colors): these stay for a
quick check from a terminal, or when the app's LEDs do something strange (with the LED spy, below).
- `led list` numbers the devices whose LEDs we can set (only reads). On a test PC: 1 throttle, 2 rudder,
  3 DualSense, 4 WarBRD, 5 MT-50CM3. Then, for each bound device, how its LEDs were found: "by its serial" (the
  Virpils), "the only one with its USB IDs", or "by its USB parent" (twins without a serial, told apart by Windows'
  device tree); twins it can't tell apart get no LEDs, and it says so.
- Hidden: `led pair` shows, for each device plugged in with LEDs we know (bound or not), where its input is read
  from, its USB parent, the LEDs that parent alone finds and what `run` finds: each line should end with "the same".
- `cargo run -p sidestick-output --example usb_tree_probe` (a dev probe, only reads): every Virpil and Sony HID
  interface with its place in Windows' device tree, up to the root. A device's interfaces should meet at one
  `USB\VID_…&PID_…\…` line; for a tester with twins or a hub, it shows whether they can be told apart.
- `led identify <device> <led>` blinks that LED white until Ctrl+C (`--seconds 10` stops by itself), then puts
  the device's own colors back, and says how long each write took (~3 ms on the throttle).
  An LED is `board:number`, the boards being `addon` (1-4), `onboard` (1-20), `slave` (1-20), `extra` (1-10),
  numbered as in Virpil's VPC_LED_Control. The numbers don't follow where the LEDs sit: `identify` finds them.
- `led set` sets one LED to `red`, `green`, `blue`, `yellow`, `cyan`, `magenta`, `white`, `orange`, `off`
  or `#RRGGBB` (4 levels per channel on Virpil). It stays until `led reset` or Virpil's software changes it. On a Loupedeck
  (`round:0` to `round:7`, `key:9` to `key:20`, `key:9:ring`) only `led identify` is worth it: its lights go back when the command ends.
- Doesn't touch vJoy: safe with Joystick Gremlin running. Needs the exe on HidHide's whitelist (like `run`).
- `led baseline <device>` shows the device's baseline (in the app: the device's own colors, set in Set up LEDs):
  the colors shown when no action and no mode drives an LED.
  `led baseline 1 onboard:1 green` sets one, `led baseline 1 onboard:1 none` removes it. Stored with the
  device's binding (`bindings.toml`), so the device must be bound; LEDs not listed are left as Virpil has them.
- Hidden: `led probe` reads each device's LED report as it is (changes nothing): for an unknown firmware.

In `run` (and the app's Switch on): profiles drive LEDs with the LED actions and mode colors made in the app
(`leds = [ … ]` in the file, RECIPES.md "LEDs"; older hand-written forms still read).
What to expect: the baseline shows at the start, an LED follows its button within a few ms, blinks keep
their rhythm, and on Ctrl+C (or a crash) the devices get Virpil's own colors back ("LEDs back to the devices'
own colors."). If a session was killed together with its notifier (closing some apps' terminal tab does
that), the next `run` first says "The last session didn't end cleanly: LEDs of N device(s) back to their own
colors.". `--stats` adds `LED <average> (<worst>) ms` when LEDs were written. A warning at the start
for an LED with nothing to fall back to (G6), and if Virpil's configurator or LED tool is running (G2).

### A logoff at the desk (a dev tool, not the app)

```
cargo run -p sidestick-app --example end_session
```
With the window running (On), sends it what Windows sends at a logoff, without logging off. Expect "WM_ENDSESSION
handled in" about 200 ms, the app gone, and in the session log `ended: session_end`, "Stopped: vJoy outputs back to
neutral", "LEDs back to the devices' own colors." and "switched off before the session ended". It only reaches our
own watch window: a real logoff also needs every other window of the app to answer (EDGE_CASES E5).

### The DualSense probe (a dev tool, not the app)

```
cargo run -p sidestick-output --example dualsense_probe -- list
cargo run -p sidestick-output --example dualsense_probe -- color 255 0 0
cargo run -p sidestick-output --example dualsense_probe -- players 21
```
`list` only reads: the Sony controller's HID interfaces (USB or Bluetooth, report sizes). `color` sets the lightbar
(red, green, blue, 0 to 255), `players` the five white LEDs under the touchpad (a mask: 1 + 4 + 16 = 21 lights the
first, middle and last). Tried on a DualSense by USB (2026-11-20, IDEAS.md): both work. It keeps the color
until it's switched off or Steam sets it; `color 0 0 255` puts a blue back. Bluetooth is written, not tried.

### The probe: a tester's device, step by step (`sidestick-probe.exe`, sent on its own)

```
cargo run -p sidestick-probe
cargo build --release -p sidestick-probe
```
The second makes `target\release\sidestick-probe.exe`, the exe a tester gets (no tester build needed; DESIGN.md
"Device health", the probe). Double-clicked, it lists the game controllers (vJoy left out; twins told apart by their
interface and what they have), asks for a number, then walks through 5 steps, Enter starting each: hands off 5 s,
slowly one way (3 turns), slowly the other way, fast spins (each until Enter), then unplug and plug back in (3 s read
after). After each step: how many readings and what moved ("Moved: Z 0 .. 4095, 1203 changes"). Its file goes next to
the exe, `probe-<VID>-<PID>-MI<nn>-<date>.txt` (UTC): the device, each axis's HID usage and logical range, then every
input report, raw and on -1 .. 1, under a `# step n` line each. No serial, no path, no user name. Read only. **HidHide**:
a hidden device is invisible to it; it says how many and to add its exe on HidHide's Applications tab. The console
stays open at the end ("Press Enter to close").

### `check`: is a profile file valid?

```
cargo run -p sidestick-app -- check docs\examples\profile.toml
```
Expected: `OK: "Star Citizen", 21 stacks, 26 actions`. The example shows every setting:
- conditions (`when` / `when_any`): a precision curve while a button is held, a button that only works with
  the brake lever pulled;
- zones: the throttle's afterburner detent as a button of its own (`zone = { id = "z3", name = …, in = [80, 100] }`,
  then `from = { zone = "z3" }`);
- macros: a landing sequence on one button, countermeasures repeating until pressed again (`steps = [ … ]` in the
  action, `repeat_ms`);
- keyboard and mouse: a combination on a tap, the right mouse button on a hold, a wheel step per press
  (`to = { key = … }`, `to = { mouse = … }`);
- buttons: a flip switch that clicks both ways (`pulse = "both"`), an inverted button (`invert = true`), one button
  with a tap and a hold (`press = "short"` / `"long"`), a toggle (`toggle = true`);
- modes (`[[mode]]`, `start_mode`, `mode =` on a stack, `switch =` actions): a Missile mode where the trigger
  fires missiles, toggled by button 5.

With modes, `check` also lists the tree: `Modes: "Default"; "Combat" (in "Default"), start; "Missile" (in
"Combat")`. Errors in modes are reported like the rest: a mode that doesn't exist, used twice, or whose parents
loop back to it; an action with both `to` and `switch`; a switch on something other than a button; a switch
that isn't the last action of its stack, or two switches in one stack.

Warnings (`Warning:`), for things that work but probably aren't meant:
- a vJoy axis that only conditional mappings drive: it rests at neutral whenever none of their conditions holds;
- a mode no switch turns on, and that isn't the start mode: it's never active.

A button that alternates two modes (Combat ⇄ Flight) is one stack per mode, each with a hard switch to the
other.

With zones, `check` gives each one as written and as the app shows it: `Zones: "Afterburner" 80 to 100 % of
travel, shown 80 to 100 % (one-sided)`. In the file, a zone is always in % of the axis's travel, from its low
stop (device space, DESIGN.md); the app shows it the way the axis reads: one-sided 0 % at rest, `one-sided,
resting at the high stop` for an inverted lever, `centered` -100 … 100 for a stick (`95 to 100 % of travel, shown
90 to 100 % (centered)`). Axis conditions are stored the same way. Warning: a zone nothing reads.

With merged axes (`[[merge]]`), `check` lists them with how their sources read: `Merges: "Rudder"
(center-split, one-sided sources)`. With split axes (`part = [low, high]` on axis actions): `Parts of axes:
stack 1, action 1: 50 to 100 % of travel, shown 50 to 100 % (one-sided); …`. Errors: a merge without exactly two axes, the same
axis twice, a `from = { merge = … }` that doesn't exist, a part with low above high, a part next to a preset.

An axis moved by steps (`[[stepped_axis]]`, DESIGN.md "Encoder to axis") is refused without two different buttons of
devices, with a button that moves another one or with `clicks` outside 10 to 400. `set_axis = { stepped_axis = "sa5", to = 21 }` on a `[[stack.action]]` or as a cycle
row's only step is refused with a `to` outside -100 to 100, in a macro and on anything but a real button; an axis that isn't there is no error, it does nothing.

A saturation (`saturation = { vjoy = 1, axis = "x" }` on a `[[stack.action]]`, DESIGN.md "Saturation") is refused with a `max` outside 5 to
75, moved (`by`) by anything but a device's axis or a stepped one, or by its own axis.

A screen (`screen = { on = { device = "…", button = 12 }, text = "Gear" }`, or `value = "output"`; on a strip `strip = "left", part = "top"` for the button, DESIGN.md "The Screen action") is refused
without a `text` or a `value`, with more than 3 lines or 3 decimals, with a value on a button or a hat, with `held = true` on an axis, with
a `stays_ms` outside 500 to 60000 or with anything beside it in its action. Its look (`look = "dial", turned = "left"`, `from` and `to`, `icon = "airplane-landing"`, `picture = "Master arm-1f3a9c2e"`) is refused
beside the wrong one of the two (`look` goes with a `value`, `icon` or `picture` with a `text`, one of the two; `again` has a `picture` only beside another), with `from` over `to` or on an axis, and on a strip unless it's `"number"` or `"bar"`.

With axis presets (`preset = { id = "…", name = "…" }` on an axis action, or the name alone in older files), `check` mounts them from the presets folder and says where
else each is used: `Presets: "Soft pitch" (1 here, used by 2 axes in 1 profile elsewhere)`. A preset that isn't
in the folder is a warning, `Warning: … that axis runs straight until it's back`: the profile still loads ([EDGE_CASES A4](EDGE_CASES.md#axis-presets)).

### `presets`, `preset copy`, `preset make`: axis presets

A preset is a named axis setup in its own file, in `%APPDATA%\SideStick\profiles\presets\curves\`
([docs/examples/preset.toml](examples/preset.toml)); profiles link it by its ID (a rename changes only its file). To
try them:

```
cargo run -p sidestick-app -- preset make "Soft pitch" <profile> --stack 2
```
Makes a preset from stack 2's axis action (`--action N` for another action of that stack): writes
`presets\curves\soft-pitch.toml`, and links every axis of that profile with exactly that setup to it (the profile file
now says `preset = { id = "…", name = "Soft pitch" }` there). Axes with the same setup in other profiles are listed; `--link-all`
links them too.

```
cargo run -p sidestick-app -- presets
```
Each preset, `used by N axes in M profiles`, and where (profile, stack, action). A profile that doesn't load is
printed first, with its error. A profile linking a preset that isn't there still loads (that axis straight) and
isn't named here: `check` on that profile names it.

```
cargo run -p sidestick-app -- preset copy "Soft pitch" <profile>
```
That profile gets its own copy of the preset where it used it (the setup is written into the profile), to
change it there; the preset and the other profiles are untouched. `presets` no longer lists that profile.

`<profile>` is a file, or the name of a profile in the profiles folder.

Add `--print` to see the profile the way the app writes it (defaults left out):
```
cargo run -p sidestick-app -- check docs\examples\profile.toml --print
```

To see the error reports, copy the example, break it, and check the copy:
```
copy docs\examples\profile.toml my-test.toml
```
Then edit `my-test.toml` and check it again, for example:
- misspell a setting (`invrt = true`) → the line of the typo, and the settings allowed there;
- in the brake lever stack (the one with `range = "one-sided"`), replace its deadzone with
  `deadzone = { center = 0.1 }` → `stack 3, action 1: a one-sided axis (brake lever, throttle) has no center deadzone`;
- set `vjoy = 17` → `vJoy device 17 doesn't exist (1 to 16)`.

A typo stops the check at the first one. Wrong settings are all listed at once. Wrong numbers (like vJoy 17) are
checked once the settings are right. Delete `my-test.toml` when done.

### `trace`: what starts when a game launches

```
cargo run -p sidestick-app -- trace
```
Start it, launch the game, wait until you're in game, press Ctrl+C. Writes `trace-<date>-<time>.log` in the
current folder (`--out <file>` to choose). Read-only, safe any time. The log holds your paths and window titles:
never commit it (Git ignores `*.log`).

### Crash file: when the app crashes

If the app crashes (a bug: Rust calls it a *panic*), it prints one line saying where it wrote what happened:
```
SideStick crashed: <the error>
What happened is in %APPDATA%\SideStick\crashes\crash-<date>_<time>-01.txt
```
The file holds the version, the time, the command (its name only), the error, the last 50 lines `run` printed,
and the call stack. Your folders are written as `%APPDATA%`, `%USERPROFILE%`, your user name as `%USERNAME%`.
The last 10 crash files are kept. Nothing is sent anywhere. The next `run` says once:
`Last session ended badly: what happened is in <file>.`

**Every crash, never rotated**: each one is also appended to `%APPDATA%\SideStick\logs\crashes.log` (its time, the
error, where, its crash file and the session log's last 30 lines before it; the fail-safe's test crashes marked
`· TEST`). Capped at 2 MB: past that, newer crashes go to their crash files only and `crashes` says "(full…)".
It's only emptied on demand:
```
sidestick crashes            how many (real ones and tests), where, and "(full…)" once capped
sidestick crashes --clear    empties it
```

To try it (hidden commands, for testing only):
```
cargo run -p sidestick-app -- crash
```
Crashes at once. Safe any time (no device, no vJoy).
```
cargo run -p sidestick-app -- run <profile> --panic-after 5
```
Crashes after 5 s of `run`: the file has the start lines and device events, and the vJoy outputs must still go
back to neutral and be released (check with `list`: nobody holds them). Uses vJoy: **Joystick Gremlin closed**.
Then a normal `run` says "Last session ended badly" once.

**A helper thread** of `run` (the device listing, the focus watcher) that crashes is restarted once:
`RED FLAG: device listing crashed, restarted` (while the focus watcher is down, nothing counts as in front:
macros stop). Ending without a crash counts the same (`RED FLAG: device listing stopped (DirectInput didn't
start: …), restarted`): `run` never goes on half-working. A second crash of the same one within 60 s stops `run`, like any crash of the main loop
(`run failed: device listing crashed twice within 60 s: stopped, to be safe`, vJoy back to neutral). The next
`run` says `Last session: a part of the app crashed and was restarted: …` or `Last session ended badly: …`, as it
was. To try it:
```
cargo run -p sidestick-app -- run --panic-thread backdoor
```
(`backdoor` is the device map's thread, the one listing devices; `watcher`, which needs a profile linked to a game; or `leds`, which needs a device with LEDs in the profile or
a baseline: the LEDs go back to the device's own colors at each crash). That thread crashes 5 s after it starts: restarted after 5 s; `backdoor` and `leds` crash again 1 s after the
restart, so `run` stops at about 6 s, its "run stopped" alert heard right after "restarted" (in game); `watcher`
crashes again 5 s later; with `watcher`, D25's own watcher (VPC software in front) crashes every 5 s too and restarts by itself (1 s, then longer, up to a minute; its crash files marked TEST, `vendor front: the watcher stopped` in the session log). Uses vJoy: **Joystick Gremlin closed**.
With the window: `$env:SIDESTICK_PANIC_THREAD = 'leds'; cargo run -p sidestick-app -- gui --on` (a profile with LEDs): about 6 s after the
start the engine goes Off by itself, the notification "Switched off by itself" with "A part of SideStick crashed twice. Your
controls were released.", and the session log has `stopped: leds_twice` under the English line (what the next start
reads, DESIGN.md "The doctor" point 9, step 5).

### Session log: what each `run` did

Every `run` writes `%APPDATA%\SideStick\logs\run-<date>_<time>-01.log`: each line it printed (devices online /
offline / changed, `ready:` lines, polling fallback, profile switches, warnings, errors), the status once a
minute (`status (last minute): …`, with that minute's update rate, longest gap, thinking time, update → vJoy
time and CPU), with the GUI the window's watchers (`watch (last minute): window redraw delay … , GPU 3D …`:
how late the window drew while it had the focus, the whole GPU's use, ours and the game's, the last full-screen
program or the profile's game in front), the window's `gui: drawing: …; gpu priority: …` at the start and each
priority change, how it stopped (Ctrl+C, an
error, or `crashed: …` with the crash file). **While Off** the window writes its own minute line,
`watch (last minute, Off): window …, GPU 3D …, CPU … %`, into the log the last `run` left,
else a new one started with the window (`(the window, Off)`). The device map writes `device map: the start's look found N of M bound devices in X ms`, then a
`device map: …` line per device plugged in late, found at a new address, with a new USB ID or to confirm. A device
listing over 300 ms writes `slow: devices checked (instance IDs) in … ms` (or `devices listed (DirectInput)`, `LED
interfaces listed`): with a game polling the devices it can take seconds, only ever on the map's own thread, so at
most one such line every 10 s. The last 10 logs are kept. Same privacy as the crash file, nothing
sent. To try it: `run` for a bit over a minute, Ctrl+C, then open the newest file in that folder:
```
explorer %APPDATA%\SideStick\logs
```

### Device setup: its captures and what we found in them

A device card's "···" › **Setup** (Off only) measures the device's axes (DESIGN.md "The doctor" point 9, step 4). A device
set up already opens on its saved results, to tweak; "Capture again" runs the full capture. For now,
every capture's raw readings are kept in `%APPDATA%\SideStick\captures\capture-<date>_<time>.csv` (`ms,move,axis,value`,
move 1 to 4, 5 the results), nothing sent. Kept per device: the first and the last two full captures, and the last two partial
ones newer than those (a "Capture again" with axes ticked, its third line `# only the axes …`); the others go when a
capture reaches its results, each named in the session log (`capture pruned: …`). To see what the analysis finds in one, axis by axis (kind, rest, noise,
ends, the rest zone suggested, a jump, a center held by the vendor's app), in % of travel:
```
cargo run -p sidestick-core --example analyze_capture -- %APPDATA%\SideStick\captures\capture-<date>_<time>.csv
```
Expect, on a LEFT MT-50CM3 raw (no vendor deadzone or smoothing): noise ±0.04 % at most, every end at 0 and
100 %, X and Y rest zones 6 to 8 % wide and off center (its damped base and Z riser, H1). With a VPC deadzone set,
"held center true" on the axes it covers.
Its hands off leaves spikes out first, as the app does (DESIGN.md "Live health" point 11): it says how many readings
went, and an axis the app would ask again for (touched).

**Hands off on real data** (point 11): every capture of a folder (copy `%APPDATA%\SideStick\captures` into
`target\caps` first), each axis's spread raw then its spikes
left out, and which read as touched; then a `record` CSV polled as the capture and as the checkup's measure:
```
$env:REST_CAPTURES = "target\caps"; cargo test -p sidestick-core --test rest_replay -- --ignored --nocapture captures
$env:REST_RECORDING = "C:\path\to\the\recording.csv"; cargo test -p sidestick-core --test rest_replay -- --ignored --nocapture recording
```
Expect: healthy axes keep their whole spread (nothing left out), a capture with a hand on the stick touched; on a WarBRD's
spikes after its flash, Ry 2.0 wide raw and about 0.011 once they're out, at both paces.

### Watchers during a test (`tools/spy`)

**Launches and Switch on are timed**: each launch of the window
writes its steps to `%APPDATA%\SideStick\logs\launches.log` (the last 50 launches; on the console too), e.g.
`device scan done at 4348 ms`, `vJoy check done at 7518 ms`, `the GUI filled at 7543 ms`. The window shows at
about 0.5 s; the GUI fills once the first device scan and vJoy check are done. The first measure, Star Citizen
running: the scan 4.2 s and the vJoy check 3.2 s. Switching on writes `Switched on in … ms` to the session log.
The launch's time is `the waiter: every row in at … ms`; `the GUI filled` comes after
the time to look (2.1 s by default) and the fade. The session log says when each launch probe answered (`doctor: the launch's vJoy in … ms`).

**The launch's waiter** (DESIGN.md "GUI", "Loading at launch"): the gauge beside the status rows at every launch with a
window, then 2.1 s to look (yours to change: the cog, Settings, Default times, "Start screen"; "Click to continue": a click or a key goes on at once). `SIDESTICK_LAUNCH_SLOW` (dev builds only) holds `vjoy`, `hidhide`,
`administrator`, `devices` or `listing` that many milliseconds ("vjoy=12000"); without it nothing changes.

**A wait that keeps coming, for real** (dev builds only): `SIDESTICK_PROBE_HANG=vjoy=3` holds the first 3 vJoy probes of
the light checks after the launch 13 s each, past their 10 s limit (`hidhide`, `devices` too):
```
$env:SIDESTICK_PROBE_HANG = 'vjoy=3'; cargo run -p sidestick-app -- gui
```
Expect, while Off, about every 15 s: "vJoy didn't answer" (red toast, footer red), then its end once the probe answers;
the third time no toast: the doctor's vJoy line has the orange card "vJoy didn't answer 3 times this session" with
"Got it", said once (the bell). The session log names each probe past its limit and each late answer.

**A window crash** (the app lives in the tray, DESIGN.md "Views and navigation" point 4): start the app with
`SIDESTICK_GUI_PANIC` set to a number of seconds, and every window crashes that long after it opened:
```
$env:SIDESTICK_GUI_PANIC = '12'; cargo run -p sidestick-app -- gui --on
```
What to expect: each crash writes its crash file (the terminal says so), the engine stays On (the status line goes
on, no switch-off, vJoy and the LEDs as they were), and a new window opens on home **behind** the other windows,
without taking the focus, with an orange toast "The window crashed but SideStick stays on" and "Show in folder" (its crash file). In game (the profile's game in front),
each crash plays Windows' "Exclamation" and the 4th "Critical Stop". The 4th crash
within 10 minutes stops the app: `the window crashed 4 times within 10 minutes: stopped, to be safe`, switched off as when the window is
closed (vJoy back to neutral, the LEDs back). With the tray on, the dot stays through the crashes (it's on its own
thread) and its menu answers; while a new window waits out exclusive fullscreen the dot is orange and its hover says
"The window crashed but SideStick stays on". Uses vJoy while On: **Joystick Gremlin closed**. Without the variable:
nothing changes. A window that won't open (a GPU driver reset; no switch to cause it on purpose) is no crash: the
terminal says `a window couldn't open (…): tried again in 3 s` (then 6 s, 15 s), the dot orange meanwhile; the 4th
failure stops the app: `a new window couldn't open, tried 4 times over 24 s (…): stopped, to be safe`.

**The window's helper crashing** (the fail-safe's guarantee): start the app with
`SIDESTICK_PANIC_THREAD` set to `controller` (or `backdoor`, `leds`), and that thread crashes 5 s after it started,
then 1 s after each restart:
```
$env:SIDESTICK_PANIC_THREAD = 'controller'; cargo run --release -p sidestick-app -- gui --on
```
What to expect: the terminal says `Stopped: vJoy outputs back to neutral and released` and `LEDs back to the
devices' own colors` **before** `SideStick crashed` (the crash file comes after the outputs); if letting go hangs, the crash file is
written anyway after 2 s; the window shows Off,
"Switched off by itself: the window's helper crashed" and a red toast "The window's helper crashed and restarted". 1 s later
the second crash: Off, "crashed twice within 60 s: switched off, restart the app". The window still closes cleanly.
Uses vJoy while On: **Joystick Gremlin closed**.

**The brightness** (DESIGN.md "Brightness"): the sun in the title bar, there with a Loupedeck Live or a DualSense in the devices, On or Off. Expect: the
Loupedeck's screen and round buttons and the DualSense's lightbar (On) fall together, never to black; closed at a low level, the Loupedeck's own look comes
back full; so does it after a crash, On or Off (below full, a second `sidestick notifier` process stands by for that); opened again, the level is where it was (`settings.toml`, `[lights] brightness`, written a second after the last move).

**The Screen action** (DESIGN.md "The Screen action"), with a Loupedeck Live in the profile: **+ Add** › **Screen** on any input. Expect: its window opens; Ctrl + press on a
touch key fills "Show on", a round button is refused in orange, a click on the field opens the 12 keys between the strips' six parts, with a dot on those that show something, grayed when another input's Screen has it
in this mode: picked or pressed, refused, an orange line says by what, "Go to that input" goes there. **Look**: a row of live pictures of the key, only those its input can feed (Text and Icon on a button; a strip: Number, Bar and Text), a click picks one and the words stay. Under it, what the one picked has to set: the side a
dial is turned to, "What the game gets / Where it is" on an axis, a game's number's decimals, its "From" and "To" (empty: a scale that grows), the icon from its list, found by its words. "A picture of yours…" in that list takes a PNG or a JPG (`%APPDATA%\SideStick\icons` has the copy); it's then first in the list, with a "×" while no profile uses it, and "+ Another for the second text" gives the second text its own.
Delete the copy by hand: the key shows its words, the window says so in orange and the findings in yellow. A graph shows the value since the window opened.
The picture over a text is the key with it, its value live, on its light, else on the mode's color or the
device's own; "Press again" ("While it's on" on a zone or a game's state) adds a second text and its picture.
**What lights the key**, beside the pictures: a list each for Background, Data (a number, an icon; not on a text) and Ring (the look's own ring, or a frame), the winner first, a color per state, then the mode's color or the device's own. Pointed at, a light shows on the pictures; a part pointed at on a
picture lights its list's name. A click on either opens the LED editor on the step that lights it, a small picture of the key beside its title. "+", then Ctrl + press an input or pick a game's state or a zone: green, its editor opens, Cancel takes it
away; so does Cancel on a Screen just added. On an input whose stack is another mode's it asks where the light goes; on a preset's it adds nothing and says why. "×" takes the part off, Ctrl+Z brings it back; none on a light from a group or a preset. On, a mode switch leaves the open window as it is: the view follows once it closes. A strip has "Color…" instead.
On: the key shows it on its light, nothing changes under a finger, a running number redrawn 20 times a second at most; its cable pulled and back, the same again; Off,
every key its number, white on black.
**The keys' lights**: the 12 keys are on the Loupedeck's LED canvas, over its round buttons, a device set up before too. A mode's color, an LED action, a blink or a sequence on one: the whole square
lights, its words black or white, whichever reads best. **A Screen's own light** ("+", its own input first in the list): green on the second text (on the only one otherwise), a card per text, each press turns the text and the light together; "Load preset" with a toggle ticks "Press again". An LED action added on a round button or a touch key starts on "This key", its own light: saved as a preset, each button that loads it lights its own; on a stick's button it's orange and lights nothing. "This key also shows" on the key's own page. "Buzz on each key" in its cog: a short hum per press while On, ticked or not at once.
**A key's data and ring**, from any LED editor (a key, then "Background", "Data" or "Ring" under the canvas) or in the profile's file: `{ this_key = "data" }` or `{ this_key = "ring" }` among an LED line's `targets`, or a key by its address, `led = "key:9:data"`, `"key:9:ring"`. Expect: On,
data colors the number a value shows (never its name nor its unit, nothing on a text), ring draws a frame around the key; each comes, goes and blinks on its own, back to the words' black or white and to no frame. A mode's
color and "Inputs held" leave them alone. In a mode's `leds`, a group, the device's own colors or an app signal: refused as it loads, with why.
On a strip (Ctrl + touch one of its thirds): On, the part shows its value once, then as it changes and 1.5 s more ("Stays after a change"), the strip's bar in the others and after; a finger on the strip brings the
whole bar back at once; no white line left behind; Off, the bars alone.

**Encoder to axis** (DESIGN.md "Encoder to axis"): on any device's page, a button's "···" › "Make it an axis with another button…". Expect: Ctrl + turn fills the
blue field, a red record button turns one blue, a bin clears it (the merge's dialog alike, with Ctrl + move); "Try it" follows the knob at once, On or Off, and stops with the hand; a button held steps on after 0.4 s. On: a vJoy axis in the live output moves the same way, starts in
the middle, stays there through a mode change and a cable pulled for a few seconds, goes back to the middle after 9 s.

**The LED spy** (an LED doing something strange): start the app with `SIDESTICK_LED_TRACE` set,
```
$env:SIDESTICK_LED_TRACE = '1'; cargo run -p sidestick-app -- gui
```
and the LED thread writes `%APPDATA%\SideStick\logs\led-trace-<date>.log` from Switch on: each LED the engine
changes (`engine: LEFT VPC Stick MT-50CM3 slave:7 = Sequence(…) since 23102 ms under green`), the canvas's cover,
an app signal, the baseline, a device reset and every write to a device (`write …: slave:7=red`), with the time.
Without the variable: nothing written.

The session log records the GPU, the window's lag and the CPU itself (above: no longer needed during a test); to
cross-check from outside, two read-only scripts, each in a terminal tab (they touch no device and no vJoy; stop them with Ctrl+C):
```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\spy\spy.ps1
```
New crash files (their first lines), the newest session log's warnings and once-a-minute status, and the app
starting or stopping, every 5 s.
```
powershell -NoProfile -ExecutionPolicy Bypass -File tools\spy\gpu-spy.ps1
```
The GPU's 3D use every 5 s: the whole GPU, Star Citizen's, SideStick's, and SideStick's CPU. In a real flight
it showed the game holding 85-95 % of the GPU while our window had the focus.

### Profiling: where the CPU goes (samply)

For performance work: records a real `run` and tells which
functions used the CPU, ours, DirectInput's and vJoy's. Needs `cargo install samply` and Microsoft's **Windows
Performance Toolkit** (from the Windows ADK installer, only that box ticked). Recording uses
Windows' event tracing: **a UAC prompt** to accept, and `run` runs elevated for that time. Uses vJoy: **Joystick
Gremlin closed**.
```
$env:CARGO_PROFILE_RELEASE_DEBUG = 'line-tables-only'; cargo build --release -p sidestick-app
samply record --save-only -o target\samply.json.gz .\target\release\SideStick.exe run --stats --seconds 30
```
The build keeps the release exe where HidHide expects it, with function names for samply. To read the profile:
`samply load target\samply.json.gz` opens it in Firefox Profiler (Chrome or Firefox). Or in text: `samply load -n -P 3333 target\samply.json.gz` in one terminal, then, with the token from
the URL it prints, in another:
```
.\tools\samply-summary.ps1 -Profile target\samply.json.gz -Server http://127.0.0.1:3333/<token>
```
Expect (a real setup of 4 Virpils, 30 s): ~2 s of CPU in all, most of it the main loop waking on each
device report and reading it; the profile logic (`Evaluator::step`) a sliver; the device scanner ~0.3 s, mostly
at start.
