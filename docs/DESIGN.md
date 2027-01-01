# Design

Agreed design decisions, with the reasoning. Edge cases live in [EDGE_CASES.md](EDGE_CASES.md).

## Good citizen rule (security footprint)

The app must never look like malware to Windows Defender or to anti-cheat software. Never:
- global keyboard / mouse hooks that capture input (keylogger pattern)
- code injection into other processes
- reading or writing other processes' memory
- running as admin (never; elevation only for the vJoy configuration step)

Allowed: read-only queries with minimal rights, the same ones Discord, Game Bar, OBS and Steam use for game
detection: the foreground window (`SetWinEventHook` on foreground changes), process list, exe path
(`PROCESS_QUERY_LIMITED_INFORMATION`). The launch trace is an opt-in diagnostic command, never on in normal use.

**During normal use, the app sends nothing** over the network (no telemetry, no update checks without asking: a check only on a click, or at launch once the user ticked
"auto check on launch", off by default: [Settings](#settings-in-the-cogs-overlay-or-where-theyre-used)).
Only an explicit user action sends something, e.g. a problem report the user chooses to send.


Note: an unsigned exe can get a SmartScreen "unknown publisher" warning on first run whatever it does. **We stay
unsigned** ("Testers and reporting", the release zip, point 5).

## Device identity

Problem in Joystick Gremlin (JG): devices have no stable internal identifier. When a Windows or firmware
update changes a device's PID, JG can't be told that the device it was looking for is the new one.

Design:
- **Internal ID**: the app generates a UUID per device. Mappings refer only to this ID, never to hardware IDs.
- **Label**: a human-readable name for display only. Editable any time, never used for matching.
  **Renamed from the card** (two devices with the same name; Windows can only rename per model, so
  the name is ours, in SideStick only): **"Rename…" in the device card's cog menu**, On or Off (everything points at
  the ID: nothing breaks, nothing resets). **Windows' name stays as subtext** under ours (the reports and the doctor
  still need the real one); clearing the field brings Windows' name back; **unique per PC**, as zone names are in a
  profile. **As built**: the rule in `bindings::name_for` (trimmed,
  30 letters at most (about what a card shows), unique whatever the case, **Windows' own name exempt**: going back to it always works, EDGE_CASES
  D28), written onto `bindings.toml` as it is now, On or Off (the engine's own writes only refresh a fingerprint); the
  dialog checks as it's typed. Only "Rename…" checks it so far ("Tell them apart" and `bind --label` don't: D28). Windows' name in gray under ours on the card (the name a point over a heading, the gray
  line a point under the body), each on one line, cut short with "…" (the whole on hover), and "ours (Windows')" in HidHide's lines, the doctor and the checkup
  report. The running engine's messages keep the old name until the next Switch on (D29).
- **Fingerprint**: what we use to find the physical device:
  VID, PID, product name, serial number (if the device reports one), axis/button/hat counts,
  USB path / interface index.
- **Matching**: on startup and on hot-plug, each bound device is matched against connected devices by fingerprint.
  - Exactly one confident match: bind it automatically (and notify, see settings below).
  - Partial match (e.g. same name and layout, new PID) or several candidates: ask the user (["Which device is this?"](#which-device-is-this-confirming-a-doubtful-one)).
  - No match: device is offline (see EDGE_CASES.md, "unplugged").
  - What counts (`crates/core/src/bindings.rs`, unit-tested):
    - **confident**: same VID, PID, name, axes/buttons/hats and interface, and the same serial (USB port
      ignored) or, for a device without serial, the same USB path. Its fingerprint is refreshed silently
      (e.g. new USB path), no notification: it's a reconnection, not a rebind.
    - also **confident**: same serial, VID, PID, name and interface with other axes/buttons/hats (changed in
      the vendor's software, D11). Bound, with a notice saying what changed.
    - also **confident**: the same serial and vendor ID with a new product ID (a VPC save or a firmware update
      that changes the PID): bound, with an orange notice saying the USB ID changed (it's
      why devices have our own IDs: a serial is the device's). Found by the backdoor (DESIGN.md "The device map"), its address being new.
    - also **confident**: a device without a serial on another USB port, everything else the same, when it's the only one of its
      model bound and the only one plugged in (D39): bound with a quiet note, its new port saved.
    - **partial**: the same serial with a new vendor ID or a new name (renamed, D3); same name
      and controls with new USB IDs; same USB IDs and name with new controls and no serial; or a device
      without serial found on another USB port when there are several of its model (D1).
    - two different serial numbers are always two different devices.
    - a connected device goes to one binding at most; a confident match is never offered to another one.
- **Rebind**: one action re-points an internal ID at a new physical device; all mappings keep working.
- **Identify mode**: "press a button on the device you mean", to pick between candidates.
- **Files**: device bindings (internal ID → fingerprint) are per machine, in a separate file from the profile
  (mappings), so a profile can be shared between PCs and only the bindings are redone.

Bindings file, format 1, in `%APPDATA%\SideStick\bindings.toml` (written by `sidestick bind`):
```toml
# bindings.toml (per machine)
format = 1

[[device]]
id        = "3f2a9c4e-..."
label     = "Right stick"
vid       = 0x3344
pid       = 0x412F
name      = "VPC Constellation ALPHA-R"
serial    = "..."
interface = 0
path      = '\\?\hid#vid_3344&pid_412f&mi_00#...'
axes      = ["x", "y", "z", "rx", "ry", "rz"]
buttons   = 32
hats      = 1

# profile.toml (shareable, see docs/examples/profile.toml)
[[stack]]
from = { device = "3f2a9c4e-...", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
```

### Rebind notifications

Automatic rebinds are notifications like any other: see [Notifications](#notifications).

### Which device is this? Confirming a doubtful one

A plugged-in device that may be one we know (a **partial** match above) waits for the user, who had no way to answer in the window: its card
said "Not found: is it plugged in?" when it was. Sketch: [docs/gui/confirm-device.html](gui/confirm-device.html). **Built**
("As built" below).

1. **On the card** of each known device it may be, a fix link in place of "Not found": **"One like it is plugged in → Is it this one?"**, at the
   card's usual level (red when the profile needs it, orange when optional or unused).
2. **A click opens "Which device is this?"**, in "Tell them apart"'s pieces: the plugged-in device's small card with its axes moving live, what
   differs from the one we know (name, controls, USB port, serial number) and a dropdown: the known devices it may be, then "A new device".
   **Nothing is picked beforehand**, even with one candidate; Done waits for a pick. Under it, what the pick does. Cancel: asked again later.
3. **A known one**: it keeps its mappings, LEDs and calibration; mappings on inputs it no longer has stay, marked "gone" (D11).
   **"A new device"**: a card of its own with nothing set up; the known one stays offline.
4. **A pick can be taken back from the cog** (for both): **"Not this device…"** on a confirmed one, "Not a new device…" on a new one.
   Things go back as they were before the pick and the window asks again. What was set up on a known device since stays with it. On a new one, the entry
   is there only while nothing is set up on it (no calibration, no mapping: nothing to lose); after that, "Remove this device…".
5. **No Ctrl+Z** (the same rule as "Tell them apart", D21): Ctrl+Z is the profile's, one list of steps per profile; the pick is this PC's.
6. **Off only**, as the other setups of a device: while On the line stays, its hover says to switch off first.
7. **The notice** "{device} looks changed" says so for a pad that only moved too: "One like {device} is plugged in", "It stays offline until you say which one it is, on its card.".

**As built**: `sidestick_core::which_device`.

- **What the pick needs to be taken back is with the device**, in `bindings.toml`: `[device.was]`, its fingerprint before the pick, or `picked_new = true`. So it
  works after a restart. Written only after a pick: a build from before refuses a file that has one. Another unit taking the place or "Tell them apart" naming it ends it.
- **A pick keeps the calibration**, whatever the serial or vendor ID says now; the checkup's baseline and the health follow too. The command
  `sidestick bind N --id` does the same when the device was in doubt.
- **The cog's entry shows only where it leads somewhere**: the device plugged in, and asked about again once put back. Not when its twin is plugged in
  too ("Tell them apart" swaps them), nor when nothing else is left it could be (D39 would find it again by itself). "Nothing set up" on a new one: no calibration, LEDs, name
  of its own, profile, parked stacks or LED preset.
- **Identical ones plugged in at once**: with their twins bound, the card's line is "Identical twin: tell them apart", the case where both moved included (it said "Not found"). With only one
  known, there's no twin to tell it from: this window, which follows the one the user moves.
- **What differs** has a "USB ID" line too: a new product ID alone would show no difference. The USB port shows only when the USB IDs are the same and no serial settles it. With several known devices, only what's
  true of all of them shows before a pick.
- **The mappings counted** ("2 mappings use inputs it no longer has") are every profile's.
- **An ignored device** (H14) asks nothing on its card; it's in the list when another one asks.
- **The doctor** says the notice's words for a device in doubt, not "Plugged in?".

### Another model replacing a device: the rebind

A stick dies and another model takes its place, or an imported profile names a device the user doesn't own: the
profile's stacks move to a device that is there. The same model is automatic already ("A device swapped for another
unit", [Device health](#device-health-calibration-and-diagnostics)); this is the deliberate case, the first step of
[IDEAS.md](IDEAS.md)'s "converting a profile to other devices".

1. **How it starts: a deliberate action, with a hint**, never a dialog popping up by itself (a second stick may be
   plugged in to be added, not to replace). A **link on the card itself**, never in its "…" menu (seen at a glance):
   - on the **missing** device's card: **"Replace with…"**, at the card's own level: red on a required device, gray
     on an optional one (the 11-27 rule: any orange asks first; the link is on the card, not a doctor's finding, so
     nothing new asks at Switch on). It stays until acted on, so the user can start from there any time;
   - on a **new** device's card, while a device of the profile is missing: a **yellow** "Replaces [device]?", a
     confirm dialog first; "don't ask again" for that device in that profile (the missing card keeps its link).
   - **An imported profile's device** not owned: the same link on its (missing) card binds it to one that is there.
2. **The matching**, in the look of "Tell them apart" ([sketch](gui/tell-them-apart.html)) and import's "Which one is
   which?": the two devices side by side; pressing an input of the new one lights it; **clicking a new input lights
   what it's linked to on the old one**. Links are one to one, **between inputs of the same kind**
   (EDGE_CASES D35: a hat to four buttons later): clicking another new input moves the link there
   and unmarks the input it held before, if any. **Preassigned**: axes by their DirectInput name (X to X, Rz to Rz: roll
   and twist on almost any stick), buttons and hats by number; each linked input carries a mark. An old input with
   no link stays flagged on the new card, never dropped.
3. **What follows: a move, not a copy**: the stacks and **every reference** to the old
   device (a condition on another device reading its button, a merge, a zone) move to the new one, so nothing
   elsewhere is left pointing at the old one. **What doesn't** (the device's, not the profile's): the calibration
   (the unit's: "Axes to calibrate"), the LED layout (the model's: "LEDs to set up"); the vJoy fit is checked again.
4. **LED actions are never removed** (an LED action from a device may drive this one's LEDs or another's, and
   the removed device's LEDs may be driven from another device's stack). The action's place and its target are apart:
   in the old stack targeting another device's LEDs, it moves and keeps working; **targeting the old device's LEDs**,
   wherever it lives (the moved stack or another device's), it's kept and **flagged** ("LED of [old], not in this
   profile"), as a condition reading something removed (P16). The matching's last screen sums them up ("5 LED actions
   point at [old]'s LEDs: to set up"), **each a link to that action, where the user picks one of the new device's LEDs**.
   An LED step in the matching itself (two models with similar layouts): later, once more brands are known.
5. **The old device leaves the profile** once the matching is done, its stacks parked as any removed device's
   ([GUI](#gui), "bringing back"): the profile never reads it, even plugged in again.
   That parked entry is the snapshot: **"Redo the matching"** starts from it; the edits made on the new device since
   are lost, and the confirm says so. Small fixes later: a stack's copy and paste ([IDEAS.md](IDEAS.md#copy-and-paste-a-whole-stack)). **The parked entry
   remembers "replaced by [new]"**: brought back while the new one is in the profile, **both cards turn red**, "[old]
   was replaced by [new]: keep one" (a sure reading; two devices driving the same output on purpose stays legitimate).
   To go back to the old device, the user runs the rebind the other way.
6. **Several profiles: one at a time, as each is loaded** (EDGE_CASES D34). The rebind runs in the
   profile in front only; another profile still using the old device gets point 1's hint when it is loaded, and its
   matching opens with the links made the last time (the same pair of models), for the user to confirm or change.
   Never a pass over every profile at once.

## Pre-map (vJoy assignment + basic remap)

**Its job: a solid base the user then works on**, nothing
clever: each device's axes to axes, buttons to buttons, hats to hats, on a vJoy device (the basic remap,
`passthrough`). Sketch: [pre-map.html](gui/pre-map.html) (validated).

1. **Never on the fly.** The user adds their devices to the profile first; nothing is mapped meanwhile. Then the
   **Pre-map** button (on home, by the devices) opens the proposal. **It's usable whenever Off and the profile has a device**:
   plain when every device in the profile is mapped, and lit (a sky blue outline) when the profile has a **new** device: one that is new to the profile (not new to the app or
   the doctor) and has nothing mapped (no "Pre-map now?" offer when a device is added: the lit button is enough).
   Grayed while On, like every profile edit, and **for a profile with no device**,
   hinting "This profile has no device: add the ones you need, then use Pre-map."
   (the profile is already red for it); with no profile at all (the onboarding should never leave one),
   "No profile yet: click + New to make one." The dialog's subtitle: "Each device's axes to axes, buttons
   to buttons, hats to hats, on one vJoy device. A mapped device keeps its mappings when it moves to another vJoy device."
2. **The proposal: a list, device → vJoy device**, worked out with every new device known at once. The rule:
   **a device's inputs are never split over several vJoy devices**; biggest devices are placed first (the most axes, then buttons, then hats: axes run out first), each on the
   first vJoy device where **all** its inputs fit (axes, buttons and hats, counted on the vJoy device as it's set
   up on this PC, not vJoy's maximum), so a small device (a rudder) lands beside a bigger one whatever order the
   devices were added in. No "big device" threshold: a device is "big" when it doesn't fit beside another.
   Accepted: two small sticks can share one vJoy device, the second one's axes renamed (its X on Rx); the
   user moves one if they want it alone.
3. **The user changes it as they want** before anything happens: a vJoy device per line (each vJoy device's room
   shown, e.g. "axes 6/8, buttons 40/128", its numbers sky blue: they are what to read, not the devices' own counts, as an input
   that drives no vJoy output takes no room; a choice that doesn't fit is red and **Do it** stays grayed until it's
   fixed), or **Ignore**, a checkbox in the device's line:
   it stays in the profile with nothing mapped, doesn't light the button again, and shows
   ignored in the list next time; unticked, the line takes its proposal back. "Ignore" alone lights Do it (it's kept). Adding vJoy devices from here: later (below).
   **A vJoy device picked that's too full shows what it would need**, "axes 9/8", the 9 alone red: each output counts once, whatever
   drives it (curves, a trim, another mode), and no more on the vJoy device it leaves. A vJoy device made smaller can hold
   something it doesn't have with a count that isn't over (Rx on X, Y and Z: "axes 1/3"): no red number, the red line under the cards says it.
4. **Nothing is mapped until Do it.** Then only what isn't used yet is mapped: inputs the user mapped by hand are
   never touched (`passthrough::add_new`). Names are kept where free (Z → Z), otherwise the next free axis, each axis's Range as for any new mapping
   ([Off / On](#engine-states-off--on)); buttons
   and hats keep their number when free, otherwise the lowest free one; what doesn't fit is reported (R2, R3).
   One edit: Ctrl+Z undoes the whole pre-map.
5. **Devices already mapped** show in the list on their vJoy device. **Moving one retargets it**, never remaps
   it: its stacks stay as they are (curves, zones, modes, macros, conditions: conditions read physical inputs and
   zones, never vJoy outputs), only where its outputs land changes, in every mode. **Outputs follow the vJoy
   device they pointed at**: swap two devices' vJoy devices and
   every output aimed at one now aims at the other, whichever device's stack it's in (A's button sent to C's vJoy
   device follows C). **A device of the profile that isn't plugged in counts**:
   when every device of a vJoy device moves
   to the same other one, plugged in or not, the whole vJoy device moves, and the dialog shows the absent ones'
   lines ("offline, moves too"). On a **shared** vJoy device where only one device moves, only that device's own
   outputs follow it; another device's output aimed there stays (we can't tell which device it meant); a merge's outputs
   move only when their whole vJoy device moves. A clash on the new vJoy device (its X already used): the next
   free one, as in 4. The dialog says the game's bindings for a moved device must be redone (R6), **except in a
   swap** (a swap is how a game's mix-up gets fixed): vJoy devices trading places whole, in a
   closed ring, keeping every output's number (no other mapped device landing there, nothing short or renumbered:
   a new device may land beside, it maps after), so each line says only "Swaps with {other}." (two), "Takes the
   place of {other} on vJoy {to}." (three or more in a ring), plain (gray), not orange; an unplugged device going
   with them "Not plugged in, goes too: …", nothing to rebind.
   A shared vJoy device left by only some of its devices, a chain ending on a free vJoy device, or a smaller
   vJoy device renumbering keeps the move line (core `pre_map::rings`). One edit, one Ctrl+Z. To reassess in testing.
6. **Not new, so no pre-map**: a device of the profile that gains inputs (new firmware, another layout),
   inputs left unused on purpose. The user maps those by hand. **An offline device of the profile is listed**,
   tagged "offline", planned from the inputs it had last time (it was met before,
   so what's known is used). Only a device never seen (no known inputs) still just follows its whole vJoy device (5).
7. **Engine side** (`crates/core/src/pre_map.rs`): a mapped device's
   vJoy device is the one most of its own stacks' outputs go to (the lowest on a tie). A vJoy device "moves whole"
   when every device on it goes to the same other one: then everything aimed at it follows, whoever's stack, merge
   or macro it is. A device that fits nowhere is proposed where there's the most room, so its line is red. Do it maps
   the new devices biggest first too (the biggest keeps its axis names). The dialog's room and red lines come from
   Do it itself, run on a copy, so what it shows is exactly what Do it makes. "Ignore" is kept in the profile as
   `mapped_by_hand = true` on the device's `[[device]]`.

### vJoy control (the pre-map's second part)

The pre-map's first part works on the vJoy devices as they are;
this part, built after it, handles **not enough vJoy devices, or one too small** (R2, R3). The principle:
everything is explicit and the user decides.

1. **Always shown, read only**: the vJoy devices as set up on the PC (how many, axes, buttons, hats), in the
   pre-map's room boxes. No admin rights, no risk. **Their axes come from vJoy's report descriptor in the registry**,
   not `vJoyInterface.dll`'s `GetVJDAxisExist`, which said 8 for a vJoy device set to 4 (the test; COMMUNITY.md); the DLL only when the registry can't be read.
   **A vJoy device made smaller under what's mapped on it** counts as not fitting too (vJoy
   1 cut to 4 axes under 8 showed 8/4 yet "Nothing to do"): a red line, Do it grayed, and growing it offered when
   that makes it fit.
   **A vJoy device that no longer exists under what's mapped on it** counts as not fitting too (seen with
   a tester: vJoy updated, vJoy 2 gone, the yoke still on it; the doctor points to the pre-map, which must not say
   "Nothing to do"): its card shows it missing, red, Do it grayed, and the dialog says what to make ("Needs one more
   vJoy device: vJoy 2 with …") with point 2's two buttons. **The doctor points to the pre-map first**.
2. **When something doesn't fit**, the dialog says exactly what's missing ("Needs vJoy 1 with 128 buttons made
   bigger, never smaller.", "Needs one more vJoy device: vJoy 2 with 127 buttons.") and offers
   two buttons: **Open vJoy's settings** (vJoy's own tool; the vJoy devices are read again when the user comes back)
   and **Let SideStick do it**, with Windows' own UAC shield icon (admin rights for that step only, V3).
3. **A warning before every vJoy change, every time** (no "don't show again"): admin rights, the vJoy driver
   restarts (every vJoy device disappears for a moment), the app must be Off and no game running. "Let SideStick
   do it" is refused (grayed, with the reason) while On or while a linked game's exe runs (`game-detect`, in front
   or not); an unlinked game can't be seen, so the warning stays.
   **Switch on waits for it**: while a vJoy change runs and a moment after, go / no-go
   says "vJoy is being changed" (a no-go, no "anyway") and Switch on is refused. **vJoy restarted while On anyway**
   (vJoyConf, a driver update, the device disabled and enabled): vJoy's DLL lets go of every device and our writes
   fail; the output marks the device lost, takes it again every 0.5 s and sends every value it holds once back (tested:
   back ~0.6 s after the driver), a line in the session log each way. Still lost after 15 s: the
   run stops with a red flag.
4. **Bigger, never smaller**.
   What we make is a **full-size vJoy device** (8 axes, 4 hats and the most buttons): no cost on our
   side, the most room, and the live output only shows what's used. When something doesn't fit, the vJoy devices
   set up here are **made full size first** (the lowest first), **only when growing one makes something fit**
   (buttons are rarely what's
   short, so growing a vJoy device whose axes are full helps nothing and risks its bindings), then full-size ones
   added; a vJoy device picked by hand that's too small is made full size too. **Only up**: every
   axis kept (vJoy 2.2.2.0's extra ones too), never fewer buttons or hats, its kind of hats and its force feedback
   kept; buttons go up to the most no other vJoy device has when that's more (V1). Growing one can make games lose
   its bindings (R6): the warning (point 3) then names it ("Games bound to vJoy 1 may lose those bindings").
   `vjoy_setup::grown`, `grows`, `grow_args` (only where `-t` says the device is there, only up).
5. **Telling vJoy devices apart** (V1): by a different button count per vJoy device (a trick already used by hand,
   in vJoy's tool). **A new vJoy device gets the most
   buttons no other vJoy device has**.
   Identical full-size vJoy
   devices without it: maybe-later (IDEAS.md), only if tested stable.
6. **Driving vJoy ourselves**: vJoy's command-line tool (`vJoyConfig.exe`, in vJoy's `x64` folder) does what we
   need (read on 2.1.9): `-t -c 1 2 3` reports each device as the command that makes it again
   (our backup before a change, and the way back), `N -a … -b n -p m` creates one (`-l` defers it, so several share one
   driver restart), `-d N` deletes. We never use `-r` (reset). Every write uses `-f` (it replaces a device): it creates a device where
   `vJoyConfig -t` says it's missing, grows one that's there (point 4, only up) and writes an old-key device again as
   it is (below). Full-size devices get
   **continuous** hats (`-p`: 8 ways; the discrete kind has 4, no diagonals). `crates/core/src/vjoy_setup.rs` reads
   and writes it; `pre_map::needed` counts the full-size devices missing. **Tried on a real PC** (2.1.9): a change needs admin rights (one UAC prompt runs a whole batch);
   without them it **fails silently** (exit code 0, no message), so a change is checked by reading the report again,
   never by the exit code. Each change restarts the driver, **~5 s**; `-l` works (two devices made in one restart).
   Whether the other vJoy devices drop during the restart: not seen by polling their status (inconclusive), so the
   warning (point 3) still says so. **The fork's 2.2.2.0** (installed over 2.1.9, signed by Brunner
   Elektronik AG): the same tool, the same silent failure without admin rights, **~4.6 s** per restart, `-l` works.
   **The upgrade reset the setup** (vJoy's default device back, the others gone): the report taken before is the
   way back. **An old device's key can outlive it**: the tool then refuses a plain create ("Device already exists"),
   so we force (`-f`) a create only where `-t` says the device is missing (`vjoy_setup::create_args` won't
   otherwise). **A device stored under vJoy's old value name** (`HidReportDesctiptor`, sic) vanishes at the next driver
   restart (vJoy 1 left alone, gone after vJoy 2, 3 and 4 were made): the same batch writes
   it again first, as it is (`vjoy_setup::keep_args`, only where `-t` says it's there), so 2.2.2.0's driver reads it. **The other vJoy devices do drop during a restart** (vJoy 1 showed missing right after one): point 3's
   warning is right. Driver and DLL both 2.2.2 (the fork's issue 11 doesn't show here); our health check reads it. Its report
   lists **8 more axes** (Wheel, Accelerator, Brake, Clutch, Steering, Aileron, Rudder, Throttle): read and kept as
   they are, not driven: **8 axes it is**: games reading through DirectInput (Star
   Citizen, most others, our own input side) see 8 axes per device at most, so the others are never created or driven.
   **Only from vJoy's own folder**: the tool runs as admin, so
   its DLL and tools are taken only from the install folder in vJoy's HKLM uninstall entry (the same entry for 2.1.9
   and the 2.2.2.0 fork) or `vJoy` in the real Program Files (`FOLDERID_ProgramFiles`), never from the `ProgramFiles`
   environment variable or a folder found otherwise, which any program running as the user can set; elsewhere
   refused, with a line in the session log. The batch runs System32's `cmd.exe` by its full path (never the search
   path or App Paths). Windows' prompt still names "Windows Command Processor" (one prompt for the batch needs it).
7. **"Leave alone"**, a checkbox on each vJoy card of the pre-map (the way out of
   point 4 for whoever wants a vJoy device kept as it is): **never grown, no device proposed on it**; the user can
   still pick it by hand (red if it doesn't fit). Its button count still counts as taken (point 5). One stored under
   vJoy's old value name is still written again unchanged in the batch (point 6): the restart would lose it otherwise. **Saved per
   PC**, not in the profile (a vJoy device belongs to the PC, every profile's pre-map
   must respect it, and a shared profile must not carry it): `settings.toml`, `[vjoy] leave_alone = [1]`. Ticked
   on vJoy 1 of the test PC: vJoy 2, 3 and 4 added instead of vJoy 1 grown and 2, 3 added.

## Composable inputs and actions

Inputs are converted into a few basic kinds (axis, button, hat), and converters are themselves inputs,
so their output gets the full capability of that kind:
- **axis → [container]**: an axis zone or detent produces a *virtual button*. A virtual button is a full button:
  short / long press, click on press / on release / on both, toggle, double tap, and any output
  (vJoy button, keyboard key, mouse, macro, mode switch, …). A button's state can also be **inverted**
  (pressed while the input is released), e.g. for a switch that rests "on".
- **button(s) → axis**: buttons drive a virtual axis (e.g. step-by-step trim), which then gets every axis
  capability (curves, deadzones, output to vJoy axis, or zones again).
- Converters can chain: the result of one is an input to the next.
- Outputs: vJoy axis / button / hat, keyboard, mouse, mode switch, macro (more later).
- **Hats stay a kind of their own**: some games treat a hat apart (a sim's view, a diagonal as one direction), and they're built
  end to end (input, output, conditions, the pre-map) at no cost (4 per vJoy device beside 128 buttons). Virpils send
  theirs as buttons already. "A hat as 4 buttons", for games that prefer buttons: maybe-later (IDEAS.md).

**Model: a graph, shown as stacks**:
- **The guiding principle: the graph is an overpowered linear stack.** Graph features come in only when a real
  feature needs them; until then the model stays as close to today's stacks as possible (ids and ordered lists,
  no general graph engine), to avoid over-engineering.
- The data model is a node graph from the start, so merges, shared virtual inputs and long chains never need a
  heavy refactor. **A stack is one input fanning out to several chains, each chain linear** (one input already
  feeds several actions: a button to two vJoy devices, two axis actions for a precision mode). **No fan-in**
  (several sources into one node) until merges need it.
- **Order is part of the model**: the branches leaving a node keep an explicit order, because "the last live
  action wins" (C10) depends on it.
- **No loops, anywhere** (Q1, Q2): refused when loading (`check`), so every chain ends; a mode switch lives at
  that end ("a switch is the last action of its stack"). The check builds a "can trigger" map that also
  follows macros pressing device buttons, through those buttons' stacks in **every** mode (conservative:
  strict but predictable), and shows the chain it refuses. At runtime, a second net: a running macro can't
  start itself again, and a chain stops after a fixed depth. **Internal state is not a loop**: a toggle
  remembering its state is fine; a chain reading its own output isn't.
- **Virtual inputs are first-class nodes**: a converter (zones, merge, …) produces a named virtual
  button or axis, with its own stack in any mode, usable by any condition, computed from its sources before
  the stacks that read it (dependency order, possible since there are no loops). **Converters follow mode
  inheritance** like stacks: defined in the default mode (afterburner zone at 90%), inherited by child modes,
  and a mode that needs another value asks for a copy (M5, M7). Profiles may grow, but the rules stay the same.
- **On screen: stacks** (lists, as today). A canvas (boxes and wires) may come later for advanced users, as an
  option; the model already allows it.

### Buttons, as built

A button action has a setup, like an axis action (`crates/core/src/button.rs`):
- **held** (default): pressed while the input is pressed;
- **inverted** (`invert = true`), per action: pressed while the input is released. A mode switch on the same
  input reads the raw button; conditions have `not`. An offline input is released, inverted or not (O7);
- **pulse** (`pulse = "press" | "release" | "both"`): a click of **90 ms** ([a default time](#default-times); `pulse_ms`, advanced, O5) on that
  change of the input. A change during a running click is queued behind it, after a gap as long as a click
  (O6). Only real changes click: not at start, on a profile switch or when a device comes back (X8, D17).
  A click needs its conditions when it starts, then runs to its end (O8). Invert applies first.
- **toggle** (`toggle = true`): each press turns the output on, the next one off (O11). Never with a pulse.
- **short / long press** (`press = "short" | "long"`, on button and mode-switch actions): long = held **300 ms**
  ([a default time](#default-times); `press_ms`, advanced), then held until the release (O9); short = released before that, a click on the release
  (O10). One button can carry both: a tap does one thing, a hold another. Mode switches: O12.
- **Left out**: latch parked and double tap maybe later (IDEAS.md); **combos dropped**:
  modifier + button is already a condition or a temporary mode, a sequence is a macro (chords: IDEAS.md).

The engine wakes in time for a click to end (not only on input or every 20 ms).

### Action stacks

Each input (axis, button, physical or virtual) holds an **action stack**: an ordered list of actions, run top
to bottom. Each action can itself be a **pipeline** (each step transforms the previous result, e.g.
axis → curve → zones → virtual buttons).
- Reorder by drag and drop; each action can be **disabled** without deleting it; each action can have its own
  conditions.
- **Mode switch rules** (hard, temporary or toggle):
  - always **at the bottom** of the stack
  - **at most one mode switch per stack** (per input, per mode). No use case for one input triggering two
    mode changes.
- So all other actions of an input event run in the mode that was active when the event happened.
- In a child mode, overriding an input asks the user: inherit (copy of the parent's stack) or start fresh.
  See EDGE_CASES M5.

### The cycle

One button stepping through rows, one row per press, in turn: an airliner's three-position gear lever (UP, OFF,
DOWN) on rows vJoy 21, 22 and 23. `toggle` is a cycle of two on one output. IDEAS.md "The cycle" keeps what comes
next (synced to the game, a row as a whole macro).

- **The file**: `rows = [{ steps = [{ vjoy = 1, button = 21 }] }, …]`, one row a line, each a table of macro steps
  from day one, so the growth and the game's tag need no new format. **The game state a row sets** (step 5): `{ steps = [...], sets
  = { game = "msfs", state = "gear", is = "down" } }`, one value of a game state by name, as any game input (a rename
  of one of the user's names follows into it); every row tagged or none, never one value on two rows, **one game input per cycle** (a state's values now, one number's zones later; never two inputs, which could be on at once). **Until the cycle grows, a row is a single tap**
  of a vJoy button, a key or a mouse button (its `hold_ms` as a macro's tap), two rows at least (or none: a new one, not done yet); a row of more, a wait,
  a wheel step or a device button is refused when read (the file never says more than the engine plays). Nothing
  beside `rows` but `enabled` and conditions: no `press`, pulse, toggle or repeat. On a real button only: refused on
  an axis, a zone's button (resting in a zone would read as a hold) and a game input.
- **A press steps it on its release**: the armed row is sent (a click), the next one armed; after the last, row 1.
  **Row 1 is armed at load** (the profile's load, a profile switch). A cycle synced to the game starts where the game is
  (below).
- **A hold re-arms row 1, sending nothing**: a press of **600 ms** or more ([a default time](#default-times)), the cycle's own (not `press_ms`: a slow
  gear press isn't a hold). [O13](EDGE_CASES.md#mapping-evaluation): a long-press action on the same button takes the
  hold (a disabled one doesn't); its threshold is then the cycle's limit.
- **No display of the position**: the live output shows the clicks.
- **Synced to the game** (step 5; IDEAS.md "The cycle"; the engine and its editor built, the editor below):
  when the game's state turns to a row's tag, the row after it is armed, in every mode (its peers). **On a change
  only**, never each reading: a quick double press isn't undone while the game catches up. **The
  edges**: the first reading after a load or a connect is a change (the cycle starts where the game is); a lever between two positions (no tag on) or no
  telemetry keeps the plain counter, and back on a position is a change again, even the one it left (a press that
  didn't take: the cycle follows the game). It follows the game while the game isn't in front and with the cycle's
  conditions off (the position, never a click). A hold still re-arms row 1, until the next change. [O18](EDGE_CASES.md#mapping-evaluation).
- **Its clicks** (O15): each its row's hold, queued one behind the other with a gap as long as a tap's (O6): a quick
  double press sends both rows, never lost, never two at once. A started click runs to its end (O8).
- **The position across modes** (O14): cycles with the same rows on the same input share one position, in every
  mode. Offline, conditions, a live edit: as a toggle (O11): a brief dropout keeps it, a device gone re-arms row 1;
  its conditions are checked at the step (the release), a hold resets only while it's live; a live edit of its rows
  re-arms row 1, another edit keeps it. While the profile's game isn't in front, a press does nothing (as a macro,
  Q11): the position never moves without its click going out. **A row that sets an axis plays all the same**: it moves SideStick's own
  value and sends nothing to another app.
- **Performance**: a counter per action, moved on a release; its peers worked out once per profile; its clicks wake
  the engine as pulses do. A synced cycle's tags are looked at each step (a lookup per row, its group once); no
  thread, no budget change (the benchmark profiles carry 2 and 20 cycles, every other one synced).
- **Its editor** ([cycle-editor.html](gui/cycle-editor.html)): "+ Add → Cycle" on a
  button's stack; the style guide's "Steps list" (plain rows, dragged by any empty part, 🗑 on hover, right click Move
  up / Move down / Delete), **one row a line, numbered** (row 1 the one armed at load). **"Add row ›"** under the list
  opens a list: vJoy button, key, mouse button (all three from day one); a later kind joins that list. A click on a
  row's chip, or a double click anywhere on the row, opens **the row's own card over the editor** ("Row 3 · Key": a
  vJoy button's device and number, the key editor's keyboard, a mouse button), the list grayed until its Done (not grown inside the cycle's).
  **A new one starts empty and needs two rows at least**: until then Done is grayed, its hover says why, Esc does nothing, Cancel
  takes the cycle away. Any row can be deleted, the last two as well: Done waits again, the rows saved before stay meanwhile. Left with no row (the
  app closed under its editor), the card says so in orange and the button does nothing. Two notes under the list: the step fires
  when you let go, after the last row 1 again; held 0.6 s or more, back to row 1 with nothing sent, or, with a
  long-press action on the button, "the long press takes it" and the cycle stays (O13).
- **Its editor, synced to the game** ([cycle-sync.html](gui/cycle-sync.html)):
  **"Follows ⌄"** under the editor's title, the input picked once for the cycle (a Dropdown: "Nothing", counting the
  presses, or an add-on › its inputs with values, the user's own names under their heading; a number's zones later).
  **Shown only when an add-on with such inputs is installed and in the profile** ([P22](EDGE_CASES.md#profiles-and-executables); not only while its
  game runs); none: no line, the editor as before. **The values given 1 for 1 in order**, the input's own order (its add-on's table; for a name of the user's,
  its rows in the "+ Add…" form): row 1 the first value, and so on; each row shows "→ Up" after its chip. **A dragged
  row takes its new place's value** (the values stay, the rows move); a row deleted, those under it move up. **More
  rows than values**: "⚠ no value" in orange on each row past the last, a line saying what to do, Done grayed with its
  reason (the file holds no half-tagged cycle). **Fewer rows than values**: a yellow line ("Down has no row: when the
  game is there, the cycle can't tell where it is and counts the presses"), saved (to watch in testing). **A word
  removed from a name of the user's** after: its row keeps it, "⚠ Off, gone" in orange (never shifted onto another
  button); picking the input again gives the values in order again. **Its add-on not on this PC**: the line stays, the
  name orange, "MSFS isn't on this PC: counts the presses"; the cycle works, without the sync. "Add row ›" stays
  open on a synced cycle: **a new row takes the first of the input's values no row has yet**, else "no value" in orange
  (with a removed word on a row, Up, "Off, gone", Down, a fourth row has none).
  **While a row says "no value", the editor's changes wait in it** (every change is
  saved at once, and the file holds no half-tagged cycle): Done grayed with its reason, Esc does nothing, Cancel puts
  the cycle back as it was when the editor opened. Ctrl+Z puts it back to its last saved version (the
  one before the row with no value), the next Ctrl+Z undoes as usual; Ctrl+Y does nothing meanwhile.
  A value with no row: its line right under the last row, where its row would be, its start ("Down has no row:") in
  yellow (same test). The values stay with their places, the rows move (a drag or a delete moves a row's
  button, not its value; a delete drops the last place's value); "Follows" picked again deals the values afresh.
- **Its card in the stack**: "Cycle" (synced: "Cycle · follows Gear lever", ⚠ on a problem, its line on hover), then its rows in one line, "21 → 22 → 23 → G → Left click" (a vJoy button by its
  number, a key by its name, a mouse button "… click"), cut with "…" at the card's width; a double click opens the
  editor.
- **A row can set an axis moved by steps** ([Set an axis](#set-an-axis)): a saturation knob's click goes through
  21, -15 and 0 %. The cycle's rules stay as they are: a hold sends nothing, it goes back to row 1 or gives way to a long press.
- **Its vJoy buttons are used**: the device view shows them on the button as any action's outputs,
  and picking a free vJoy button (a new action, a new cycle's rows) never hands them out again.

### Macros

A macro is a sequence of steps: keyboard keys, vJoy buttons, device buttons (joystick, throttle, any input
device: a simulated press, which runs that button's action stack as if it was pressed), and waits. A macro **always runs to the end**: releasing or pressing its button
again doesn't cancel it. Only a profile switch or the game losing the focus stops it at once (Q9, Q11); a run frozen at a
wait on the game (IDEAS.md "The waits on the game") also ends, letting go, at its button's next press (it starts anew)
or once its stack is no longer in charge after a mode change, at once or when it reaches its wait (Q12).

A macro can be **repeated on a timer**: run again every N ms (counted from the start of one run to the next; a
run still going when the next is due finishes first, no overlap). A repeat is like a `while` loop: unsafe by
default, the user's choice. **Stop**: toggle with its button (default), while held, or a number of runs; also on a
mode change (a switch, a temporary mode let go, a toggle mode pressed again) or profile switch; never mid-run. A running repeat is a **warning** in the app's notification list
(EDGE_CASES Q6).

**As built (EDGE_CASES Q7–Q10):**
- **In its action** (O, 2026-11-14, as the LED presets; GUI point 9): a button's (or zone's) own macro is its `steps = [
  … ]`; a shared one is a **macro preset**, PC-wide, one file each in the presets folder's `macros\` (`[macro_preset]`,
  an `id`, a name and its steps), linked by its ID (`macro_preset = { id = "…", name = "Gear down" }`, DESIGN.md "Presets by ID") and mounted at load; a deleted one's file goes to
  `macros\deleted\` (its buttons keep a copy, `was_preset`); a missing one leaves its buttons doing nothing. Press kinds
  (short / long) apply. Hand-written `[[macro]]` sections with `to = { macro = "…" }` still read: each button gets
  its own copy, written in its action on the next save. Repeats on the action, never the preset's: `repeat_ms`,
  `repeat = "toggle"` (default) / `"held"` / a number of runs.
- **Steps**: a tap of a target (`{ key = "G" }`, `{ vjoy = 1, button = 3 }`, `{ mouse = "left" }`, `{ device =
  "…", button = 5 }`), 90 ms by default (`hold_ms`; left out, it follows the default, shown faint), then a 90 ms release
  gap (Q7); `{ down = { … } }` and `{ up = { … } }` hold a target while the steps between them run, and must nest (a
  "held while" group; a list that doesn't nest is refused); `{ wait_ms = 200 }`, or `"default"` ([a default time](#default-times); `recorded = true` on a wait recording made: "Use default timings" takes it away). A down never let go holds to the end.
- **Ranges** (waits are "signals, not holds"; built in step 6, `sidestick_core::limits`): checked when the file
  is read and used by the editors alike; a value outside refuses the profile with a message, never a silent
  rewrite. A wait **10 ms to 1 min** (recording caps a gap at 1 min); a tap's hold **from 30 ms** (a game reading
  keys once a frame can miss a shorter one); a repeat **every up to 6 min** (a timer, not a wait). An LED wait or
  sequence step: 0.1 s to 1 min (LED control). A repeat goes from 10 ms, a tap's hold up to 10 s, as before.
- A device-button step runs that button's stack only: no conditions, no mode switches (Q5, Q8).
- A macro already running doesn't start again (Q1): a button's own from its button, a preset from any button; `check`
  refuses loops (Q1, Q2), and a loop through a preset is said once it's mounted (a run never loops forever: Q1).
- A profile switch or the game losing the focus stops every macro and lets go of what it held (Q9, Q11); while the game is away, a press starts no macro (Q11). A repeat
  running is a yellow notice (Q10).
- **What counts as the game losing the focus**: the window watcher also asks
  Windows every **250 ms** (Windows can miss the event after quick alt-tabs), and **nothing in front** (lock
  screen, UAC prompt, nothing focused) counts as the game away: Win+L stops a repeating macro.

### App space and user space: what's stored vs what's shown

A principle for every value, not only axes. **App space** is how a value is stored and computed: one canonical
form, in the profile files, core and the engine, never depending on how it's displayed. **User space** is what
the user sees and types in the GUI: a view of it, converted at the edge (the view-model), like a translation.
- The engine and the files only know app space; the GUI converts both ways, in one place (a helper in core the
  view-model calls, never a formula repeated in a screen).
- Changing a display choice (how an axis reads, a language, units, a later preference) never changes what's
  stored, and never moves anything.
- In code, a type of its own when the two could be mixed up (`Travel`, below), so the compiler refuses one where
  the other is meant.
- Applied so far: places on an axis (device space, below); the GUI's words (translation files); faint default
  values (a default shown, not stored, "Faint or own values").
- When a new kind of value lands, the first question is: which is its app space, and which views does it have?

### Device space: one storage space, everything else is a view

Anything that names **a place on an axis** (zones, axis conditions' `in`, split parts, and anything new of that
kind) is stored in **device space**: **0 % at the axis's low stop to 100 % at its high stop**, the same for every
axis, in the profile, the engine and core. Centered (-100 … 0 … 100), one-sided (0 % at rest) and inverted are
**views**, converted only in the GUI, like a translation (EDGE_CASES Z2). Changing how an axis reads, by hand or
through a preset, moves nothing (Z10); a later display preference is one more view, with no format change.
- **With calibration** (device health): device space is the **calibrated** travel, which sits between the device
  and the profile. A worn stick reaching only 95 % gets its "last 5 %" zone back once calibrated, with no zone
  touched.
- **Not places**: deadzones, curves and limits are the feel applied along the way (the axis setup), not places on
  the axis; they stay as they are.
- In code: a type of its own for device space (`Travel`), so the compiler refuses a displayed %
  where a stored one is meant.

### Identity and names

The same split as app space and user space, for **what one part of a profile points at** (from a
blind test: renaming a zone while On released its button and pressed it again). Built in `crates/core`;
the GUI part (a rename resets nothing while On) is its own PR.
- **Anything another part of the profile points at has a hidden ID**: zones, modes, merges, and any new kind of that
  sort. Conditions, mode switches, a mode's parent, a stack's mode and a merge's readers point at the ID; **the
  name is only what's shown**, as a device's label is (Device identity).
- **Names stay unique** (per kind, in a profile), as a safeguard for the user, not because the app needs it: two
  zones called "Hard" are refused.
- **A rename changes one line**: nothing pointing at it is rewritten, nothing breaks, nothing resets, even while On
  (the old "a rename while On resets the zone" goes). A rename by hand in the file works the same.
- **Short IDs, given by the app** (`z3`, `m2`), so the file stays readable when we debug it. **Never reused** in a
  profile (Z11 a): a counter kept in the profile, so a broken condition still holding a deleted
  zone's ID can never quietly read a new zone that got the same one. A file with the same ID twice (a block copied
  by hand) is refused when read, with the line. Longer IDs aren't
  needed: the counter and that check already rule them out.
- **A copy gets a new ID when it's a new thing**, and keeps it when it's the same thing (Z11 b): a
  zone carried into a mode copy of its stack is **the same zone** (Z4: Afterburner at 90 % in Default, 80 % in
  Combat), so it keeps its ID; a merge is another device, so its copy ("Hard (Rudder)") is a new zone with a new ID;
  a stack pasted from another profile gets new IDs ("new profile, new stack, new copy").
- **A rename applies everywhere the thing is used** (Z11 c): renaming a zone renames it in every mode it lives in; renaming a mode, everywhere it's used. The
  zone panel says so when the zone is in several modes ("renamed in every mode: Default, Combat"). A different name
  in one mode only is a new zone.
- **A broken reference keeps the name it last knew** (C14), for go / no-go's line and "fixed by name": a zone of that
  name again and it reads that one, by its ID from then on.
- **Why now**: no profile needs keeping yet, so the format changes before the first release, not after;
  and the GUI is the way to edit, so a file that's a little less readable by hand is fine.
- **As built**:
  - **In the model**, `ItemId(u32)` on each zone (`Profile::zones: Vec<ZoneName { id, name }>`), mode and merge;
    the default mode's is 0. The model still points at them by place (`zone_input(i)`, `ModeId`, `merge_input(i)`),
    renumbered on every edit as before, so **nothing changes per update**: the ID is read only by Live edit (which
    matches zones, modes and merges by ID now, so a rename keeps every state) and the file. A broken condition
    (`Gone`) keeps the ID it last read and the name.
  - **In files**: `"z3"` a zone, `"m2"` a mode, `"mg4"` a merge, `"c5"` a preset's shared condition (2026-11-12),
    `"m0"` the default mode. **One counter for all of them**, `[profile] next_id = 5`, so a number means one thing in a profile (a zone `z3` and a mode `m3` can't
    both exist: refused when read, as a duplicate). Definitions carry `id` and `name` (`[[mode]] id = "m2"`,
    `zone = { id = "z3", name = "Hard", in = [80, 100] }`); everything else holds the ID only (`mode = "m2"`,
    `parent`, `start_mode`, switches, a merge's `modes = { m2 = false }`, `from` and conditions). A zone in several
    modes repeats its ID and name in each definition: the same ID with another name is refused, as is one name
    under two IDs. A broken condition is written `{ zone = "z3", was = "Hard" }` (C14); read, `was` re-links by
    name at once if such a zone is there. `next_id` left out or too low (a hand edit): past every ID in the file,
    a broken condition's too. Hand-written LED sequences are still found by name, in their profile (an older form,
    read only; the GUI writes none).
  - **Copies**: a mode copy of a stack keeps the zone (same place, same ID); a merge's copy of a zone gets a new
    one (`Profile::new_id`). A stack pasted from another profile (not built yet) will too. Parking keeps the IDs:
    bringing a device back finds its modes by ID, a mode renamed meanwhile is still there.
- **Once and for all: everything pointed at has an ID, in a profile or PC-wide**.
  Anything
  another part points at (a profile's zones, modes, merges; the PC's presets of every kind: curves, conditions, LEDs,
  macros; any new kind) has a **hidden ID, fixed for life**, and the name is only what's shown. **A new kind's design
  asks "does anything point at it?"**, as it asks for its app space: if yes, it has an ID from day one, never "by
  name until it breaks".
- **Stability wins over a readable file**: "if we do a good job, nobody need to edit anything by
  hand" and "if the human naming becomes a hindrance for the app stability, the human lost". A file stays readable
  where it costs nothing (a name beside an ID), never at the price of a link that can break.
- **Presets by ID**:
  - Each preset file has an `id`, a **UUID** (as devices: no collision to think about, a file copied between PCs
    included); the short counters stay for a profile's own items (`z3`, `m2`: one counter, one file, already safe).
  - A profile links the ID, **the name beside it** for a reader and a missing preset's orange line:
    `preset = { id = "…", name = "Soft stick" }`,
    the same for `led_preset`, `macro_preset` and a shared condition's preset. Read, only the ID counts; the name is
    written fresh at each save.
  - **A rename touches only the preset's file**: no profile is rewritten, so no profile's Ctrl+Z can break a link.
    Its file name follows the new name: `gna.toml` becomes `tutu.toml`, a
    file name already taken gets a number (`tutu-2.toml`), never overwritten; safe, as nothing finds a preset by its
    file name.
    Mount, "used by", a missing preset and the `deleted\` archive all go by ID; "copied from deleted preset"
    (`was_preset`) stays a name, a label only.
  - **A preset file copied from another PC**: the same ID is the same preset, its profiles find it.
  - **Two presets with one name** (a copy from another PC, a hand edit): both load; the second is renamed once in
    its own file ("Gear 2"), with an orange line saying so. Names stay unique (the safeguard), but the app fixes a
    clash rather than refusing a file every link would miss. Two files with one ID: the same, the second gets a
    new ID once (a file copied by hand inside the folder).
  - **Today's files**: a link by name is found by name once and written with the ID at the next save; a preset
    file with no `id` gets one the first time it's read.
  - **An ID given at load is the same at every load**:
    it's derived, never random, so a file the app can't write back (read-only, locked by a sync
    tool) still gets the same ID at the next launch and its profiles keep finding it. A file with no `id`: a UUID
    from its name (v5 over the trimmed lower-case name; bonus: the same-named preset of today's files on two PCs
    gets one ID, as "a copy from another PC is the same preset" wants). A duplicate's new ID, and an archived copy
    from before IDs: from the old ID (or the name's) and the file's stem. The fix is still written back at once
    (asked whether a new file and deleting the old one would be safer: no, the same failures stop
    the delete too, and a file left behind would breed a duplicate at each launch; rewriting in place, with a
    derived ID as the safety net, has no such case).
  - **One logic for every kind of preset**: saving,
    linking, detaching, editing for all, deleting, renaming, "used by" and mounting are written once for curves,
    conditions, LEDs and macros alike; each kind keeps only what's its own. A new kind of preset gets them all.
  - **As built**: `crates/core/src/
    preset_store.rs`. A kind implements one trait, `PresetKind`: its ID and name, where an action's link sits
    (`link` / `slots`: the link and its `was_preset`), how a preset goes onto an action (`put`: a curve's setup, an LED
    preset's lists through the profile's groups, a macro's steps), what "Save as" takes (`from_action`) and what a
    missing one leaves (`when_missing`: a macro does nothing). Everything else is written once over it: `Store<K>`
    (the PC's presets of one kind and their archive; `load` never refuses a file and returns the fixes for the caller
    to write back: an ID given, a duplicate ID replaced, a name taken renamed), `mount`, `uses` (by ID), `save_as`,
    `link`, `detach`, `update`, `delete`, `Store::rename` (the preset alone) and `refresh_names` (the names beside
    the links, in memory, after a rename). `Presets` holds three stores (`curves`, `leds`, `macros`). A shared
    condition isn't a kind of its own: it's a link to a curve preset, by ID like the others. The app does the same on
    disk (`crates/app/src/presets.rs`, trait `KindFiles`: a kind's folder and file format; finding a file by ID,
    writing a new one, archiving, editing for all, renaming and a profile's export (`linked_files`: every
    kind's files the profile links, by ID or name) written once). `PresetLink`'s `==` compares IDs only
    (a profile with an older name beside a link is the same profile: no "unsaved" dot, no edit). The ID of a new
    preset is made by its editor, so the editor's copy links it at once as before.

### Zones, as built

A zone is a container for anything a button stack holds (Z8), so **every new button-shaped module (keyboard,
macros, LEDs) gets a test from a zone too**.

The first virtual input (EDGE_CASES Z1–Z7): an axis action `zone = { id = "z3", name = "Afterburner", in = [80, 100] }`
makes a virtual button, pressed while the axis is in the zone (stored in % of the axis's raw travel, 0 at the low stop to 100 at the high one; the GUI shows it as the axis reads, 0 … 100 one-sided, -100 … 0 … 100 centered: Z2; with the
conditions' hysteresis). Its own stack (`from = { zone = "z3" }`) does anything a button does (held,
click, toggle, long press, mode switch); conditions (`{ zone = "z3" }`) and temporary modes read it. It follows
its axis stack's mode (a mode copy carries its own zones); missing when its axis is offline. **Gated by its
axis stack's conditions and its own** (EDGE_CASES Z9): while
either is false, the zone is missing (its button released, like Z6), and back in only once fully inside. A
gate that reads a zone sees it as it was one update before (the zones are being worked out). The engine makes the zones' buttons before each step, so everything
after reads them like real buttons. In files, zones are found by their ID ("Identity and names", above); a zone nothing
reads is a warning.

### Keyboard and mouse, as built

A button action can send a key, a combination or a mouse button instead of a vJoy button: `to = { key =
"LCtrl+F1" }`, `to = { mouse = "right" }`, `to = { mouse = "wheel-up" }`. Every button behavior applies
(held, click, toggle, long / short press, invert), and so do zones (Z8). EDGE_CASES K1–K6:
- **Sending only**, with `SendInput` and scan codes (what games read), never a hook (good citizen rule).
- **Keys as printed on the user's keyboard** (K2): letters and symbols found on the current layout at start;
  named keys (F1, Ctrl, numpad, arrows…) the same everywhere.
- **Only to the game** (K3): a profile linked to a game sends keys only while that game is in front, and
  releases them when it loses the focus. Nothing stays stuck (K5).
- **Combinations** (K4): modifiers down first, up last; keys tracked one by one across actions.
- **Wheel** (K6): a step per press. **Mouse pointer from an axis**: later (IDEAS.md).
- **Picking the keys: a virtual keyboard**.
  **One key editor**, the
  same for the key press action and for a single step of the macro editor: a key with up to two modifiers
  (LCtrl+LShift+F1: "makes more sense for gamers") or modifiers alone (one or two: Ctrl+Shift for a game binding), no timing. It shows a **75% keyboard** (a full one "is a bit much"; sketch:
  [gui/key-editor.html](gui/key-editor.html)): no numpad, Insert, Scroll Lock, Pause and the menu key; **"Numpad and
  more"** adds them at its right, and opens by itself when the pick or a real key pressed is one of them. The shape
  follows the layout (ISO for AZERTY, ANSI for US). Its keys labeled as printed
  on the user's keyboard: the Windows keyboard layout active when the app starts, as K2 reads letters. A click picks a
  key; left and right Shift / Ctrl / Alt are keys of their own, and so are the Win key and Esc. **No Record in the key
  editor**: recording lives only in the macro editor, outside its steps (point 9 there), where timing and chords
  matter. No "type its name" field any more. **A real key pressed lights it**: while the key editor is in
  front, the keys held down on the real keyboard (Windows' key state, as the macro editor's Record reads it) show
  lit and pressed together they pick that combination; no button, no timer. **Only while Off** (while On, buttons mapped to keys send real keys and would light it): while On,
  clicks only, as the macro editor's Record. Esc and Alt+F4 keep their usual job
  there, and with the Win key they are picked by a click. Only keys a keyboard has (no F13–F24 or media keys: IDEAS.md
  "Keys no keyboard has"). No marking of the keys a profile already uses.
  **As built**: one layout read at the app's start (`keyboard::start_layout`), the
  key editor's labels and the engine's scan codes both from it; a key whose Shift sign differs shows both, as on its
  keycap (`1` above `&`); a key the layout leaves empty, or typing what a key before it types, is grayed; Clear empties
  the pick and the keys stay as they were until a key is picked; the real keys are read only while our window has the
  focus (a key typed in another program never lights it); on a layout with AltGr, the left Ctrl Windows presses with
  it is left out (AltGr alone is `RAlt`). A new key press still starts on F13 (not on the keyboard: its chip says it).
- **A game running as admin** (K1): Windows drops our keys; `run` says so, once per game. We never run as admin.
  Run as admin all the same: no "Start {game} normally" notice (our keys reach
  it then), one orange "SideStick runs as administrator" at the first Switch on instead; a second launch, refused
  the admin copy's mutex, says in a Windows message box that it can't bring that window forward, and ends.

### Merged and split axes

- **Merge** (two axes → one), user's choice of method: **max** or **center-split** (one axis drives
  one half, the other axis the other half; e.g. two toe brakes → one rudder axis). There's no third, sum ("Both added"): adding an axis to another is a [trim](#trim).
- **Split** (one axis → two): the split point is configurable (not only 50 / 50), each part is rescaled to its
  own full range, and each output can be reversed. E.g. `-1 … 0 … 1` → `0 … 1` and `0 … 1`.

**As built (EDGE_CASES T1–T4):**
- **Split = `part` on an axis action** (T1), no new node: `part = [low, high]` in % stored like zones (Z2: raw travel; the
  action's `range` still says how the whole axis reads). The part is a one-sided axis of its own: **rest at its low
  end, full at its high end, and `invert = true` turns it around**;
  one-sided
  settings only (ends deadzones, one curve, limit, invert); its output rests at the low end. No preset next to a
  part. **The GUI's "Split" picks the rest once, when it creates the parts**: each part rests at its end nearest
  the other part, the split point (`[12, 45]` and `[49, 90]` rest at 45 and 49), set with `invert`; a part on its
  own rests at its low end until the user turns it. Never recomputed afterwards: removing one part leaves the
  other as it is.
- **Merge = `[[merge]]`** (T2): a named virtual axis of two axes, a device's or one [moved by steps](#encoder-to-axis) (no zones or merges as sources yet),
  read as `from = { merge = "…" }` in stacks and conditions, in every mode. `how` (T3):
  `max` (furthest from rest), `center-split` (second source minus first, each by its travel). `range =
  "one-sided"` for sources no axis action reads. Max reads one-sided when both sources do.
- **Offline** (T4, D15): a merge works on its live source; frozen or gone by its sources' devices.
- `run` opens every device a profile reads: stacks, merge sources and conditions (`Profile::devices`).
- Trim (buttons → axis): parked (T5, T6), then built as ["Encoder to axis"](#encoder-to-axis), below. A merge can read one (2026-12-25).

**Merges in the GUI and in modes:
**
- **Shown on its sources, like a linked preset**: the file and the engine keep `[[merge]]` and its own stack (app
  space); the GUI shows that stack on **both source axes**, the heading saying "merged axis · Rudder" in green, and
  "Edit merge" (sources, method) in the "…" menu. No virtual device in the device list, no canvas: simple to read.
  Creating one (the input's "···" → "Merge with another axis…"; no longer in "+ Add") asks for a name, each source (device, axis) and
  the method. **The merge starts with a copy of the stack that drives** (the axis it's created from; the other
  one's if that axis has none), so the game sees no change. **One copy, in Default**: the axis's
  stack there, which the child modes inherit as usual; no copy per mode. A child mode where
  the axis had a stack of its own shows the merge's inherited stack once merged (the axis's own kept, overridden):
  Copy / New stack there as usual. **The merge replaces both axes' stacks in every mode**, child modes' own
  included: copying them would ask which side wins when both have
  one in Ground, a question with no good answer for the user; replacing all makes the merge feel like what it is,
  a new device. "Not merged in this mode" gives that mode's own stacks back. **A new merge is merged everywhere** (its switch on in Default), whatever
  mode is looked at, with no question. The axis it's created from is the
  user's choice, an empty stack too: no other safeguard, except one question when that stack is empty and the
  other axis's isn't: "The other axis has actions: start the merge from its stack instead?".
- **The merge's stack overrides its sources' stacks, which are kept**:
  in a mode where the merge is **merged** (its switch, below),
  its stack in charge there runs (its own or inherited; empty too: an empty stack is a deliberate choice) and the sources' own stacks don't run (the engine skips them when the modes change, not on every update); they stay
  in the file, untouched. **"Delete merge…"** (was "Unmerge": "Unmerge" would be ambiguous
  next to the switch) drops the merge and its stacks, in every mode (edits made to them too; Ctrl+Z), and both axes
  run their own stacks again: deleting a merge never loses anything. Asked first, listing the conditions it breaks
  (the question then red). **Never refused**: the
  merge's zones go with its stack, and a condition reading the merge or one of its zones becomes a broken condition
  (go / no-go (c), replaces "refused while a condition reads it"). **A stack is always whole**:
  the one in charge carries everything (output, curve, zones, conditions); nothing is taken from one stack and the
  rest from another. The merge's copy gets its own copies of the zones, with their stacks, named "Hard (Rudder)" (a zone
  shared with the axis's own stack would be defined twice once the axis runs it again; found by the random test);
  their ranges read in the merge's travel (adjust them by hand for "one each way"). Delete merge drops them.
- **Merged or not is a switch per mode**:
  every
  input, a device's or a merge, behaves the same, one stack per input per mode, inherited down the tree. **The
  merge itself is only a switch**, merged or not, **inherited like a stack**: a mode follows its parent unless it
  says otherwise. Merged in a mode: the merge's stack in charge there runs, the axes' don't (kept, overridden); not
  merged: the reverse. The user says it, nothing is worked out, so a merge can't be unmerged by accident.
  **Stored as the differences only**: a mode matching its parent stores nothing, and switching it back to its
  parent's value removes the entry (as "use parent's stack"). In the file, on the `[[merge]]`: `modes = { Ground =
  false }` ("merged again" in a grandchild is the same syntax, `true`). Renaming, deleting or moving a mode carries
  its switch along, as its stacks.
  **The merge's value always exists**: the switch only decides which stack runs. A condition reading the merge's
  position works in every mode; the merge's zones fire only where it's merged (they live in its stack). Watched
  for odd cases.
  **The rule, one function for the engine, the check and the device view** (`Profile::merge_state`): a walk up the
  tree to the first mode that says, worked out when the modes change, never per update.
- **On the input, not its stack**: the merge is a property of the input. The input line keeps
  what it shows, and "merged axis" becomes a **status button aligned right**: green, merged in this mode; a
  **note** (gray ⓘ), a merge there but not merged in this mode (try the note first; yellow later if too quiet);
  orange / red when a finding applies (the warning ladder). With no merge, the usual "···" with "Merge axis…".
  As built: "⇄ Rudder" in green, "ⓘ Rudder" in gray. Its menu (Off or On): Edit merge…, **"Not merged in this
  mode"** / **"Merge in this mode"**, Delete merge…. This frees the
  stack's header (the merge's menu there was out of reach in an inherited stack).
  **The stack's header**: "Merged axis · [name]" between the device color and the mode color; its sub text
  ("with …", "its own stack kept") in a "?" whose hint holds it.
- **Modes**: a merge's stack is inherited like any stack (Q4): editing it from a child mode goes to the parent
  ("Edit anyway"); **"Copy"** puts the parent's stack in this mode, on the merge (a softer rudder for landing).
  **"New stack"** on a merged axis goes to the merge (what's shown), with no question; to give an axis a stack of
  its own in a mode, switch the merge off there first.
- **Zones and conditions on a merge** count in the merge's own travel (its device space): 0 % at its low end, 100 %
  at its high end (center-split: 0 = the first source fully pushed, 100 = the second). While merged, a source's own stack (and its zones) is kept but
  doesn't run; a condition reads the merge's zones (the source's own zones don't run
  while merged, C14).
- **The Split creator** (built): "+ Add" → "Split axis" on an axis; the travel as the axis
  reads, the two yellow split handles (a gap allowed, each part 2 % at least) and the white ends; each part's card
  "Low · -100 to -4 %  → vJoy 1 Rx ▾": its output picked there, resting at the
  split point (T7: the low part inverted). Each part becomes a curve in the stack.
  **The axis's output goes to the high half**: the high part starts on the vJoy axis
  the whole axis drove (a throttle with its reverse at the bottom keeps its thrust where the game knows it), the low part on a
  free one of the same vJoy device (that one full: where a new axis goes), both still picked in their cards. **The low half keeps it when the output is inverted**: the
  game had its full there. "Split" replaces the old output by the two parts, in one undo; Cancel
  changes nothing. An axis with no output: two free ones. **What goes is said** under the parts, only when there's something to
  lose: "Replaces vJoy 1 Z and its 2 curves." The cases around it: [T15](EDGE_CASES.md#merged-split-and-trim-axes).
- **The merge dialog** (built): the input's "···" → "Merge with another axis…" (not in
  "+ Add": the stack says what an input does, the input row what it is); name, the two
  axes, each recorded with **Ctrl + move**,
  the method; the merge's status button on the input → Edit merge… / the switch / Delete merge…
  (a yellow question). The live bar of the sketch waits for the live values ("Live output display").
- **Methods**: center-split (two one-sided axes → one centered, the toe brakes as a rudder) and max (two one-sided
  → one one-sided: either pedal brakes; also the fix below). Sum went with [Trim](#trim).
- Sketch: [merges-and-splits.html](gui/merges-and-splits.html) (validated): the merged axis on its
  pedal, creating / editing a merge (the methods in plain words: "One each way", "The one pushed furthest", "Both
  added"), "New stack" in a child mode, the Split creator (two split handles, a small gap allowed; each part in
  the usual outline), the yellow warning.

**One vJoy axis, several drivers (C10).** When several axis actions drive the same vJoy axis,
**the last live one in profile order wins**: the rule that makes overrides work (a precision curve after the
normal one, live while a button is held). So two pedals sent to one vJoy axis don't combine: the second always
wins and the first does nothing. The GUI says so where it's certain: an axis action that **can never drive its
output** (a later one in the same mode, with no conditions, always wins) gets a **yellow warning** in its stack,
short: "driven by Pedals · Right brake" with **"Merge them?"**, which creates the max merge. A
tutorial on that warning explains it all and tells the user it means "you can fix this", not "it's broken". Yellow is a level of
its own (GUI, "Levels").

### Encoder to axis

**An axis SideStick keeps itself, moved by steps**: a knob's clicks or two buttons move it up and down, a third one puts it back in the middle. The parked
trim ([T5, T6](EDGE_CASES.md#merged-split-and-trim-axes)), widened. **On every device's encoders and buttons**.

1. **Its buttons**: up, down and an optional reset, **all three the user's to pick, nothing is guessed**. Buttons of
   devices only, on one device or two; a button moves one axis at most.
2. **An axis like any other**: its stack gets curves, zones, a vJoy axis or a game value; conditions read it through its zones. It can
   be **a source of a merge** and what moves a [saturation](#saturation) or a [trim](#trim) (a trimmed stick).
3. **The step, one setting**: **"end to end in N clicks"**, 10 to 400, 100 for a new one (2 % a click). **It sets the
   held speed too**: held, a button repeats as a game "Step" does (0.4 s, then 10 a second), so 100 clicks are 10 seconds. No faster-spin
   curve in the first version. **The clicks land on the same places from anywhere**, the exact middle among them, so counting back always
   finds it; from between two (a step just changed), the next one that way.
4. **It starts in the middle and stops at the ends**, no wrap (a heading goes through the game's own step).
5. **When it goes back to the middle**: at Switch on, on a profile switch, on reset and when its device is gone (9 s,
   D15; up and down on two devices: when both are). Gone, it's like any axis whose device is gone: its outputs ease to their rest, its
   zones let go. **A short dropout doesn't move it**, its output stays too (not D4's neutral: the value is SideStick's own). A button
   found held at a start or on its device's return is no press (X8, D16). A live edit never moves it.
6. **Managed on the input, like a merge** ("Merges in the GUI and in modes", above): shown on its buttons, **its stack replaces theirs**
   where it's on, theirs kept; **a switch per mode**, inherited, only the differences stored. A new one starts on everywhere, with an empty
   stack in Default. **Unlike a merge it holds a value**: in a mode where it's off, its buttons are plain buttons again and the value waits (a
   merge still reads it). Deleting it gives the buttons their stacks back; a merge reading it goes with it.
7. **A knob's clicks are counted, not read from the presses played for them**: a Loupedeck knob's presses go
   out at 20 a second at most, so after a fast spin the axis would go on once the hand stops. The device's thread keeps **a running count
   beside each turn's button** (`Control::Clicks`: every click so far, and the one the button plays now), the engine takes the difference. The
   first count after a connection is where it starts, never a difference. The presses still waiting when a mode turns it off don't play there
   (each press says which click it is). The presses stay as they are for conditions and the buttons' own stacks. Any other device's encoder:
   its presses, all there is.
8. **Its window** (sketch: [encoder-to-axis.html](gui/encoder-to-axis.html), validated):
   - **Created from the input's "···"** on any device's button or knob, "Make it an axis with another button…" (never in "+ Add": the stack says what an
     input does, the input row what it is). The button it's created from fills "up".
   - **Its buttons are recorded, never picked in a list** (a list covered the line explaining Ctrl + press and the
     button "may not even be on the same device"): each field has **a record button and a delete one**. Recording, it's blue and **Ctrl + press** (or Ctrl + turn)
     on the device fills it; one it can't take says why, in orange. A new axis opens with "down" recording. **One click that presses two buttons** (some of Virpil's:
     "if we register instantly, there's no possibility to assign the second one"): in every editor Ctrl + press waits 40 ms for the click's other
     buttons (30 on a WarBRD, and what two looks at a device can add), takes the last and **the same click again gives the other**. An axis or a hat is taken at once
     and so is a press that only shows an input. **A swap (⇅)** beside "up" and
     "down" puts right two picked in the wrong order; with only one filled, the other then waits for its press. **The merge's dialog alike**, with Ctrl + move. **The
     aim**: Ctrl + input should become second nature, so a new dialog that takes a device's input uses this field (`input_field.rs`).
   - **On its buttons' lines**: "Pitch trim, up" and a **status button**, as a merge's: green where it's on, a gray note where it's off. Its menu: "Edit…",
     "Off in this mode" / "On in this mode", "Delete…" (a question, red when conditions read its zones; it names the merge that goes with it).
   - **The step**: a slider from Fine to Coarse (each part of it changes the step as much), the number under it, a field to type in too, and what it
     makes: "2 % a click. Held: 10 seconds end to end."
   - **"Try it"**, a live bar: the device moves it with the step
     as set there, from the middle, On or Off. The window's own, it sends nothing; it moves by the engine's own stepping (`eval::Stepped`), so what's felt there is what's played.
     **None on the card**: a zone there shows the point moving, as on any axis; while Off that point waits in the middle, where it will start.
   - Merged, its buttons show the merge's stack; "Merge with another axis…" lists it by its name.
9. **Every click shows**: a number in % that such an axis moves gets a decimal when a click isn't a whole %, two under 0.1 %. 100 clicks on a trim of ± 30 % are 0.6 % each: 0.6, 1.2,
   1.8, where whole numbers read 1, 1, 2 and seem to miss clicks. On its Screen, in the trim's window and in the live output, all three rounded alike, so they never disagree.
10. *The performance questions*: a step runs on a click, a press or a held repeat only (its own wake, none while nothing is held); no
   thread, wait or I/O of its own; no budget change. In the benchmark profiles and the step skip's walk.

In the file (an older build refuses a profile that has one):

```toml
[[stepped_axis]]
id = "sa5"
name = "Pitch trim"
up = { device = "…", button = 28 }
down = { device = "…", button = 27 }
reset = { device = "…", button = 21 }   # optional
clicks = 100                            # from end to end
modes = { m2 = false }                  # off in this mode

[[stack]]
from = { stepped_axis = "sa5" }
```

**A button can put it at a place**: [Set an axis](#set-an-axis).

**Not this**: a wheel the device already counts itself is a plain axis ([H24](EDGE_CASES.md#device-health), the VelocityOne's trim wheel).
Parked, with the use cases: [IDEAS.md](IDEAS.md#encoder-to-axis-steps-driving-an-axis).

### Set an axis

**A button puts an axis [moved by steps](#encoder-to-axis) at a place** (sketch: [set-an-axis.html](gui/set-an-axis.html)). The case: a knob moves the
saturation of a few axes, its click goes through two presets, combat and landing. A long press puts it back at 0. The knob stays precise in between.

1. **Two ways to it**: a [cycle](#the-cycle)'s row ("Add row ›", "Axis") and an action of its own, "Set an axis to…" in "+ Add" (it makes no axis: it moves one that exists), with every press, a short one or a
   long one. Both are offered when the profile has an axis moved by steps.
2. **Two settings, the same in both**: the axis, an Input field (Ctrl + turn), and the place, from -100 to 100 %, a decimal allowed. **The place is the knob's own**,
   never what it makes of a saturation or a trim: one knob can move several, each with its own maximum.
3. **Only an axis moved by steps**: SideStick holds its value. A stick is where the hand puts it: the field refuses it and says why, in orange. So does a merge. A knob that isn't an
   axis yet: the field names "Make it an axis with another button…", as a saturation's does.
4. **The cycle's rules don't change**: it steps on the release, a hold of 0.6 s goes back to row 1 with nothing sent, so the knob stays where it is. To put it back at 0 with a hold, add
   "Set an axis to…" on the long press: it takes the hold, as any long press does ([O13](EDGE_CASES.md#mapping-evaluation)).
5. **The cycle doesn't follow the axis**: it counts its presses, wherever the knob was turned since. The axis starts at 0, so a row that sets 0 goes last: the first press then does
   something.
6. **The button is free for it only if the axis doesn't use it**: picked as the axis's reset, it has the axis's stack, not its own ([Encoder to axis](#encoder-to-axis), 6).
7. **It goes there at once**, as on a reset. The next click of the knob goes to its next place from there ([Encoder to axis](#encoder-to-axis), 3): from 21 %, 22 or 20 with 2 % a click.
   A cycle's row that sets one has no click to send, so it never waits behind another row's ([O15](EDGE_CASES.md#mapping-evaluation)) nor for the
   profile's game to be in front, as the action doesn't.
8. **On a real button only**, as a cycle: never a zone's (one on the same axis could set it back and forth without end) nor a game's input.
9. **Not in a macro**: a macro preset is the PC's and an axis moved by steps exists in its profile only. Parked until a use case asks for it.
10. **The cards**: "Saturation knob to 0 %" for the action; a cycle whose rows all set one axis says its name once, "Saturation knob: 21 % → -15 % → 0 %".
    The axis deleted, they stay, do nothing and say so in orange ([T21](EDGE_CASES.md#merged-split-and-trim-axes)); "Delete…" says how many buttons set it.
11. *The performance questions*: one value written on a press and one more step at once for what reads it, nothing on the other updates; no thread, wait or I/O; no budget change. In the benchmark profiles.

In the file (an older build refuses a profile that has one):

```toml
[[stack]]
from = { device = "…", button = 21 }

[[stack.action]]
rows = [
  { steps = [{ set_axis = { stepped_axis = "sa5", to = 21 } }] },
  { steps = [{ set_axis = { stepped_axis = "sa5", to = -15 } }] },
  { steps = [{ set_axis = { stepped_axis = "sa5", to = 0 } }] },
]

[[stack.action]]
set_axis = { stepped_axis = "sa5", to = 0 }
press = "long"
```

### Saturation

**An axis's second modifier, beside its curve: another axis, a knob say, makes it stronger or softer while flying** (sketch: [saturation.html](gui/saturation.html), validated). The word is Star Citizen's: the point of the stroke where the output is full. It
came as a merge ("Both added" moves the stick's rest) and isn't one: an axis is in one merge only, and a knob here serves several axes.

1. **What it does, counted from the axis's rest, the same on both sides**: the knob in its middle, the axis is as its curve makes it. Up, full comes
   earlier (at 80 % of the stroke, on both sides of a stick). Down, the full stroke gives less (80 %, its shape kept). **Rest stays rest**,
   centered or one-sided. The center deadzone keeps its size.
2. **An action of its own in the axis's stack, as a curve is**: modes, inheritance, conditions and disabling work as on any action. It sits under an
   output and acts on **whichever curve is active there**; its place among them changes nothing. Added by the output's **"+"**, which opens a small
   menu, "Curve", "Saturation" or "Trim"; not in "+ Add", it drives nothing by itself.
3. **Its settings**: the preset, the axis that moves it, the maximum. **The maximum is one number both ways, ± 30 % for a new one**:
   all the way up, full at 70 % of the stroke; all the way down, the full stroke gives 70 %. From ± 5 to ± 75 %.
4. **Presets like a curve's**: Load, Save as, "Edit for all N axes", through the common preset
   store. No Detach ([the built-in screen](#a-built-in-screen), 3). **The preset holds the maximum; what moves it is kept in the profile**, the same for every axis using it there (as [a preset's
   shared condition](#axis-presets): a preset is the PC's and names no device, an axis made from a knob exists in its profile only). Loaded
   on a second axis, the knob comes with it. In another profile nothing moves it yet: the axis is as its curve is and an orange line on its card
   says so, a click opening the window. The preset deleted, each action keeps both as its own.
5. **What can move it**: a device's axis or one [moved by steps](#encoder-to-axis), recorded with Ctrl + move or Ctrl + turn (the Input field), never the
   axis itself. Read as a merge reads its sources: raw, its own stack playing no part; an axis off in a mode keeps its value and still counts. A
   knob that isn't an axis yet: the field says so in orange, naming "Make it an axis with another button…".
6. **Its device gone, the axis goes back to its curve alone** after the usual 9 s (D15), eased as a handover (C2). A short dropout changes nothing.
7. **The window**: the curve editor's look: the preset's line, the graph with the curve alone dashed under it and the live point, "Now: full at 80 % of the stroke."
   It bends as the knob turns, On or Off. The curve editor's graph stays the curve alone.
8. **On the knob's own card**: "Saturation of" and the axes it moves, a click goes there, so a knob with an empty stack doesn't look dead.
9. **What it leaves alone**: **zones**, cut on the input (an afterburner zone at 90 % stays at 90 % of the lever, though the game gets 100 % earlier);
   the **output limit**, which still caps (a limit of 80 %: never over it).

**As built** (`crates/core/src/saturation.rs`):
- **Up**, the end of the stroke moves toward the rest: the end deadzones' edge at `1 - k` of where it was (`k`: the knob, 0 to 1, times the maximum),
  before the curve; never closer than a sliver (2 % of the stroke) past the rest's own deadzone. **Down**, the result is scaled by `1 - k` **toward what the axis
  gives at rest** (was: toward the output's rest; the same for every usual curve, and one that gives something at rest doesn't move it either).
  Both give the curve alone at `k = 0`. The rest is the center, the low end of a one-sided axis, the high one when it's
  inverted (O4, a lever resting at its high stop), a part's own (T7). **An axis set up straight on a game's throttle counts from its low end**
  too ([T14](EDGE_CASES.md#merged-split-and-trim-axes)).
- The axis is worked out again when the knob moves, not only when it does. Two saturations on one output are **refused at load**, one of each kind (T16). **Another saturation on it, or none, eases as another driver does** (C2): a condition's flip, its knob gone, back or read late,
  another knob picked; a new maximum doesn't (its slider follows the hand).
- **A short dropout keeps the knob where it was** (D15), a device's axis as one moved by steps.
- **What moves a linked one is written on each action**, kept the same on all by the edits (was: once in the profile, in a list of its own): a removed device's
  stacks come back with their knob, and there's nothing to clean up. Loaded, a preset another axis uses here brings that one's knob; the first one here keeps the knob it had.
- The last curve of an output deleted, its saturation goes with it; the output changed, it follows. Deleting the knob's axis, they stay, moved by nothing.
  A preset missing on this PC: the axis is as its curve is, an orange finding, Switch on not refused.
- **The window** is the action editor's frame, as the curve editor's. "Full at" and the graph follow the curve's own end deadzone: with 10 % of it, all the way up is full at 63 %, not 70.
  While Off, a knob made an axis moves in the window from its middle, as in its own "Try it". The curve shown is the one driving now; while Off, the last one whose conditions hold.
- **The "+"** is on a game's axis too (it was on vJoy's only): a menu, or a curve at once when the output has a saturation already.
- *The performance questions*: it runs per update on the axes that have one, a few multiplications: in the benchmark profiles (three axes, one knob); no
  thread, wait or I/O; no budget change.

In the file (an older build refuses a profile that has one), and a preset's, in the presets folder's `saturations\`:

```toml
[[stack.action]]
saturation = { vjoy = 1, axis = "x" }   # the output it acts on, as `to`
max = 30                                # or saturation_preset = { id = "…", name = "Strength" }
by = { stepped_axis = "sa5" }           # or a device's axis; left out: nothing moves it yet
```

```toml
[saturation_preset]
id = "…"
name = "Strength"
max = 30
```

### Trim

**An axis's third modifier: another axis, a knob say, adds to what the axis gives the game** (built), so a stick let go holds the nose up. An offset on the curve as the user made it. It takes the place of
the merge "Both added", which isn't one, as [Saturation](#saturation) wasn't: a merged knob has no stack of its own running, so its value couldn't be shown on a screen (stick and trim came together); an axis is in one merge only, so a rudder made of
two toe brakes couldn't be trimmed; and the curve and its deadzone came after the sum (a 5 % deadzone ate the first 5 % of trim, a soft center halved it).

**Everything is as Saturation's unless said here**, the code first: the action and its place under an output, the "+", what can move it, the device gone, the card, the window.

1. **What it does**: the knob in its middle, the axis is as its curve makes it. Up, the whole line moves up; down, it moves down, **the same amount everywhere**: the curve's shape, its center deadzone and its soft center stay under the hand.
   **The order is fixed**, wherever the actions sit in the stack: the curve, shaped by the saturation and scaled by the output's limit as today, then the trim added whole, the sum cut at the limit. So neither a softer stick nor a limit shrinks the trim:
   12 % is 12 %, and a limit of 80 % is never passed. With no limit, cut at the output's ends: trimmed up by 12 %, the stick fully down gives -88 %, as "Both added" did.
2. **The amount is in the output's own %**, as the live output reads it. On a one-sided axis (a throttle) the same: a knob in its middle adds nothing, down it's never below idle. **It says nothing of how the axis rests**: at Off and with the axis's device gone, the output goes to its rest,
   no trim added.
3. **Its settings**: the axis that moves it, the maximum and **"Inverted"**, for a knob that turns the wrong way (a saturation has no wrong way: up is stronger). **The maximum is Saturation's slider**, from ± 5 to ± 75 %, ± 30 % for a new one.
4. **No presets**: a saturation's share one setting between axes; a trim is one axis's, there's nothing to share.
5. **One of each kind per output in a stack**: one saturation, one trim, their conditions aside. The "+" doesn't offer the one that's there; a file with two is refused, with why ([T16](EDGE_CASES.md#merged-split-and-trim-axes)). Curves stay as many as wanted, one live at a time (C10): the two modifiers act on that one.
   A mode's own stack has its own.
6. **A knob trims one axis**, in every mode, an axis and a merge it's in counting as one ([T17](EDGE_CASES.md#merged-split-and-trim-axes)). It can move saturations too.
7. **Its window**: Saturation's without the preset's line, "Inverted" beside the maximum. The graph: the line moved, the curve alone dashed under it, the live point, "Now: + 12 %". On the knob's card: "Trim of" and the axis, a click goes there.
8. **On a screen, the knob shows the trim, not itself**: a [Screen](#the-screen-action) on the knob says "Trim 12 %" (the knob at 40 % of ± 30 %), as a plane does. Its choice is as on any axis: "What the game gets" is the trim, signed as the game gets it, "Where it is" the knob. A knob with an output of its own shows that output, as today.
   **A profile's from before [the built-in screen](#a-built-in-screen) only**: a new Screen on a trim's knob shows the knob, always.
   **The number is the trim the output has in it now**: 0 % when there's none (its condition off, no curve driving the output, another input driving it, its stack not running in this mode). An axis a mode change left where it was
   ([M20](EDGE_CASES.md#modes)) still has its trim in it: the number stays too. It's sized for the maximum. By a knob's clicks it has the decimals they need ([Encoder to axis](#encoder-to-axis), point 9).
9. **"Both added" leaves the merges**, in the window and in the file ([T18](EDGE_CASES.md#merged-split-and-trim-axes)). The two other ways stay.

In the file (an older build refuses a profile that has one):

```toml
[[stack.action]]
trim = { vjoy = 1, axis = "y" }   # the output it acts on, as `to`
max = 30
by = { stepped_axis = "sa1" }     # or a device's axis; left out: nothing moves it yet
invert = true                     # left out: not inverted
```

**The performance questions**: (1) yes, per update on the axes that have one, an addition: the benchmark profiles get some; (2) no thread, wait or I/O; (3) no budget change.

**As built** (`crates/core/src/trim.rs`; what it shares with a saturation: `modifier.rs`): the window is Saturation's, its graph and live point with the trim alone, as Saturation's shows the saturation alone. The live output has both.
**With a "Both added" merge**, a profile loads without it (T18): the loader still reads the word.

### A built-in screen

**A saturation and a trim can show their real amount on a key, with nothing to wire** (built; sketch: [built-in-screen.html](gui/built-in-screen.html), validated). Their window has a "Screen" part: pick a key, it says "Strength +12 %".

1. **In the window, under the settings**: a live picture of the key and "Show on", an Input field as a [Screen](#the-screen-action)'s (Ctrl + press the key or the device's grid; a strip's part too). Its delete button takes the screen off. None by default.
   Shown when a device of the profile has a screen, as "Screen" in "+ Add".
2. **The number is the real amount, signed**: the knob's place times the maximum, "+12 %" for a knob at 40 % of ± 30 %, for a saturation too. For a trim it's the trim the output has in it ([Trim](#trim), point 8).
   A saturation on several axes: 0 % only when none of them has it in now.
3. **A saturation's screen belongs to its preset**, kept in the profile as its knob is: every axis on the preset shows on the same key, one screen and not several. Changed on one axis, it changes for all ("Same on 2 axes in this profile.").
   - **An axis that loads another preset drops the screen it had and gets that preset's**, if it has one in this profile; else it starts without ([G36](EDGE_CASES.md#led-control)). The "Load preset" list says the key each one shows on.
   - **The preset deleted, each axis keeps its own copy of the maximum and the knob, the screen goes for all of them** ([G35](EDGE_CASES.md#led-control)). The delete's question says so and names the key.
   - **"Save as preset"**: the axis's own screen becomes the preset's.
   - **No Detach on a modifier**: an axis that wants its own takes the saturation off and adds a new one, which starts with no screen.
4. **A trim has a screen of its own**: it has no preset.
5. **"Name and lights…" opens the Screen's own window**, the same one: the name on top of the key, its three lights, its look (the five that show an amount: [The Screen action](#the-screen-action), point 11). No "What the game gets / Where it is" there. The name starts as the preset's, else "Saturation" or "Trim".
6. **It's a Screen for every rule of the keys**: one per key in each mode, a taken key refused with what shows there and a link, the top mode's wins, shown as long as its stack runs (a shared one: as long as one of its axes' does).
   **The axes of one preset count as one** there, an axis and a merge it's in too (a new merge copies the stack, its screen with it): no [G27](EDGE_CASES.md#led-control) between them.
7. **The stack's line says the key**: "saturation "Strength" · Strength knob · ± 30 % · on Button 12". The key's own stack lists it with a link, as another input's Screen.
8. **A Screen on the knob or on the axis stays**, for its own value. **A new one on a trim's knob shows where the knob is, no choice shown**: the trim's amount is the built-in screen's, one way to get it and not two. The same on every trim knob, whatever else it moves.
   The profiles that show a trim with "What the game gets" keep it: the Screen goes on as it is, its window still has the choice.

**As built, the engine** (`crates/core/src/eval/screens.rs`, `saturation.rs`, `screen.rs`):
- **It's the Screen of the keys** ([The Screen action](#the-screen-action)), held by the saturation or the trim, so every rule written for one reads it (`ActionKind::screen`): its light, its light's preset, the device's LED groups, the key's device
  removed (go / no-go says it) and brought back. Always with a key: taken off, there's none.
- **A preset's is written on each of its axes**, kept the same by the edits, as [what moves it](#saturation) is: its light with it. Differing in a file edited by hand, the first one there says it for all. So a removed device's stacks
  bring it back.
- **0 %, never a dash**, while nothing is in the output: its conditions off, its knob's or its axis's device gone. Turned off, or its stack not running, the key has its number again.
- **One on a key** (`Profile::one_screen`): the axes of one preset, an axis and a merge it's in. Two saturations of their own on one key are two (G27).
- **A Screen already on a knob when it's picked to trim an axis** goes on showing where the knob is (or its own output): it never turns into the trim's amount.
- By a knob's clicks it has the decimals they need. Above zero it says its "+", the digits staying where a minus leaves them; a Screen on the knob has none.

**As built, the window** (`screen_editor.rs`, `built_in`): the "Screen" part is in both windows, under a line. Two fields, one blue at a time. "Name and lights…" is the Screen's own pictures and lists over the
window, with "Done" only: the window's Cancel puts all of it back. In those lists its own light is named "Trim" or "Saturation". While it's open the view stays on its modes (G34).
In "Load preset", "shows on Button 12" or "no screen", with a screen in the profile. Another profile's key of a deleted preset goes too: the question says so.

In the file, `screen` beside `saturation` or `trim`: the key, its name, its light as [a Screen's](#the-screen-action), no `value`:

```toml
[[stack.action]]
saturation = { vjoy = 1, axis = "x" }
saturation_preset = { id = "…", name = "Strength" }
by = { stepped_axis = "sa5" }
screen = { on = { device = "…", button = 12 }, name = "Strength" }
```

An older SideStick can't read a profile that has one: the change log says so.

**The performance questions**: (1) the amount is worked out already on every update, the screen only reads it: in the benchmark profiles; (2) no thread, wait or I/O on the hot path, the key is drawn where the others are; (3) no budget change.

### The Screen action

**What a device's screens show, as an action in any input's stack** (sketches: [screen-looks.html](gui/screen-looks.html), the window; [screen-light.html](gui/screen-light.html), which light wins;
[screen-action.html](gui/screen-action.html), the strips and "+ Add"). First for the Loupedeck, whose step 4 it is
([IDEAS.md](IDEAS.md#the-loupedeck-as-an-input-device)). A first step on purpose.

**A touch key shows one stream and has three lights.** Its Screen's own input drives what it shows (a text or a value). Its **background**, its **data** and its **ring** are **each an LED**, lit by any input: the airspeed
shown, its ring red on the overspeed warning.
**Built**: the three lights, the Screen and its window with a list per light, "This key" in any light, the user docs, the looks (point 11).
The steps: ["The keys as LEDs, to build"](#the-keys-as-leds-to-build).

1. **As an LED action, it sits in any stack and points at the screen it shows on**: a button's, an axis's, a zone's, on any device, **a game's inputs too**.
   "Show on" is an Input field: Ctrl + press the key (or touch the strip) or the device's grid, where a dot marks a screen that already shows
   something. On a key with a screen it starts on that key; elsewhere the user picks it.
2. **"Screen" in "+ Add"** (next to "LED" until the menu went alphabetical, 2026-12-26), **offered when a device of the profile has a screen**.
3. **It shows its own input, nothing else to pick**:
   - **an axis**: what the game gets from it, the output after the curves, the saturation, the trim and the merges (on a knob that moves a [trim](#trim): where the knob is, but in a profile that had the trim there: [the built-in screen](#a-built-in-screen), 8); or where it is, before all that. **The window
     never asks which output** (the Screen sits in the mode that does the trim): it's its own stack's. Several live there at once (an axis
     split in two): the last one; none live (its condition off): the last one still, at its rest. An axis with no output: where it is, no choice shown;
   - **a game's value or number**, with its unit;
   - **a text** on any input, the only kind on a button, a zone or a game's state: up to three lines, as big as it fits; empty, the key's number.

   A value has a name small on top (the user's to type) and its unit small under it. Its game or its device away: "—".
4. **One Screen per key in each mode**, a strip's part the same (several streams of data on one screen get mixed up). A mode that wants the key to say something else has a Screen
   of its own there, whichever input it sits on: that's how a trim's value takes the place of "Trim off". **The one that shows** is the top mode's that has one running, own or inherited, as for every
   action; none: the key's number. In the window a key already taken in this mode can't be picked, clicked or pressed: the field stays as it was, a line says by what, with a link to go there.
   A Screen added on such a key starts with no key picked and says so too.
   The key's stack lists what another input shows on it, with a link.
5. **The number never changes size**: when what it can read is known, it's sized for the widest of it. If that goes below zero the minus always keeps its place,
   drawn only when negative. Range unknown (airspeed): sized for the widest read since On.
   **It doesn't tremble either**: a margin on what's drawn, on keys and strips, never on what the game gets ("As built, before the light").
6. **It shows as long as its stack runs, pressed or not**: a label is there before the press. **No conditions on a Screen**: one per mode, so the mode does that job; its stack's own still count.
   It comes and goes with its stack, as an LED action: a mode with its own stack for that input doesn't show the one under it (else the key would lie about what it does).
   **A second text, optional**: "Press again" on a button (each press shows the other one), "While it's on" on a game's state or a zone. Left empty, it says the same as the first.
   No text only while a button is held: the finger is on it.
   **On a zone it goes when the zone does**: its axis's stack out of charge or a gate closed; its axis offline takes nothing away. One turned off counts nowhere: not in the findings, not in the window's lists.
7. **Each strip is three screens**, one beside each knob: 18 with the 12 keys. **A part shows its value as it changes and 1.5 s more, then the strip's own bar again**.
   The seconds are the action's, or [the default](#default-times), 1.5 (3 were more than enough). The other parts keep the bar meanwhile; a finger on the strip brings the whole bar back at once; a part shows once as it starts to
   hold (On, a mode), a reminder of what's where. Made for a trim or a zoom on the knob beside it (an encoder to axis). A number that
   never rests (airspeed) hides the bar for good: the user's to find out, the app says nothing.
8. **Its lights are three lists**, in the window beside the key's picture: **Background** (the whole square), **Data** (the number, the needle, the bar or the icon: never the words) and **Ring** (a frame on a look without one).
   - **A list fills itself**: every LED action of the profile that lights this part in this mode, inherited ones too, the winner first ([G7](EDGE_CASES.md#led-control)), each by its input's name with its color, two if it has one for each
     state (off, then on), a blink blinking. A game's input by its game's short name ("MSFS Gear is Up"), or the user's own for the add-on. Under the background's, the mode's color or the device's own, with where it's from. Nothing lights it: the part's name alone.
   - **No color is set in this window.** A click on a light, or on that part of the picture, opens **the LED action editor** ("The LED canvas", point 16) over it, on the step that lights the part, its colors open, with a small picture of the key.
     Several on that part: the picture opens the Screen's own, else the first. None: its "+" list.
   - **Pointed at in the list, the picture shows the key with that light on.** Otherwise it shows the Screen's own light only: the others come and go.
   - **"+" adds one**: Ctrl + press a device's input, as in every editor, or pick a game's state or a zone from a list with a search. The Screen's own input comes first in it. The part is lit green and the editor opens; Cancel there takes it away.
     An input has one LED action ([G13](EDGE_CASES.md#led-control)): one that's there gets a line more. Inherited in this mode: [G31](EDGE_CASES.md#led-control).
   - **From the other side too**: any LED action can light a part of any key, picked on the small canvas (the key, then its part).
   - **"×" takes the part off that LED action**, which stays if it lights something else. **Not on a light that comes from a group** (its line says the group) **nor from a preset**: it would change lights the user doesn't see from here.
     A click opens the editor, where they take the group off, or "Detach" or "Edit for all" the preset.
   - **"+" on an input whose LED action is a preset's** adds nothing either, for the same reason: its editor opens, a line saying to detach it or edit it for all first. One turned off the same, a line saying to turn it on first.
     A button that moves an axis by steps is refused, its own stack doesn't run ("Encoder to axis"), as is an input of a device out of the profile: an orange line in the list says so.
   - **Each light is saved where it lives.** Another input's as in every editor: each change at once, that editor's Cancel puts it back; "×" is one edit (Ctrl+Z). So this window's Cancel undoes the Screen only, its own light with it.
     **A Screen just added is the exception**: cancelled, what "+" made for it on other inputs goes too, or a light would stay on a key with no Screen, nobody seeing where it's from. "×" and changes to a light that was there stay.
   - **A condition's light and another key's Screen's** are listed too; a click goes there, nothing of theirs is edited here.
   - **Data and Ring are reached by LED actions, conditions' lights and Screens only**: a mode's colors, the device's own and the app signals light the background. An orange cockpit must still be readable.

   **The Screen's own light** is one of them, built in the Screen: its editor is the same, but **the Screen decides when**:
   - **a card per text, named after it, in the order they show** ("Lights off", then "Lights on"); one text: one card, "Always". No toggle box and no "On each press" / "While held": a card's light is on as long as its
     text shows. "Press" and "Press again" would read the wrong way round here: an LED action's "Press" is the look after a press, a Screen's first text the one before;
   - **a new one is green**, on the second text when there is one (pressed, lit). **"This key" is a target of its own**: it follows "Show on". Other LEDs join as in any LED action;
   - **"Press again" ticked later starts with the first card's lines**, so nothing changes until the user changes it. A linked preset's own rule wins (next line): its "Press" goes to the second
     text at once, the pictures show it;
   - **a preset's "Press" goes on the second card, its "Press again" on the first** and ticks the Screen's; on a Screen with nothing to press (a value), only its "Press" list, the editor saying so.

   None by default: what's under shows (a mode's colors, the device's own, else black).
   **The words have no color of their own**: black or white, whichever reads best on the background at that moment, a blink's two halves included. Data with no light is as the words, Ring with none isn't there (until the looks, point 11).
   **Nothing lights under a finger by itself**: it covers the key.
   **A strip isn't an LED**: "Color" in place of the lists, one plain color behind the words, black at first. No signal, mode or blink reaches it.
9. **While Off, every key shows its number** and the strips their bars: Off is when the user maps and needs to know which key is 14.
10. **The buzz is one switch for the device**: "Buzz on each key" in its cog, since its job
    is to tell the finger that the press counted. Pattern 123, no list. Off until ticked. **Ticked, it buzzes only while On**; not ticked, never: the switch
    has the last word.
11. **The look is picked from pictures** (after the lights, step 7): "Look", a row of small live pictures of the user's own key, a click picks one. It takes the place of "A text / Its value". Only those its input can feed:
    **Text** and **Icon** on a button, a zone or a game's state; **Number**, **Ring** (a full circle; a centered axis fills both ways from the top), **Dial** (a needle), **Bar** and **Graph** (its last 30 seconds) too on an axis or a number.
    A strip's part keeps the text, the number and the bar.
    - **To set besides**: the words, the icon, the side a dial is turned to, a game's number's decimals, "What the game gets / Where it is" on an axis, "From" and "To" only when the range can't be known (an airspeed).
      The rest sets itself: a zone on that input shows as a mark. If people ask for more: one more look, never one more setting.
    - **Which end is where, by the side a dial is turned to**: to the right, the low end is at the top, as flaps go down; to the left, it's at the bottom (a pitch trim); up or down, it goes from left to right (a rudder trim).
    - **A range nobody knows** (a game's number), "From" and "To" left empty: a scale that grows, 0 to 100, then 200, 500, 1000… as the number passes each, below zero the same way. It works at once; "From" and "To" fix it.
    - **The Graph shows the last 30 seconds**, a bit under half a second a pixel. An axis, a trim or a saturation keeps its whole range. On a game's number with no "From" and "To" **its height fits what's on the graph**, or a climb of
      350 ft on a scale of 5,000 would be 2 pixels high; never under a least height, so a steady number stays flat and its trembling isn't a mountain.
    - **The screen built into a saturation or a trim** picks among the five that show its amount, in "Name and lights…": Number, Ring, Dial, Bar and Graph, from minus its maximum to plus its maximum, zero in the middle. No Text and no Icon:
      the key would no longer say the amount. Its look is the preset's, as its name and its lights are.
    - **The icon is picked once**, for both texts: the states only change the words and the lights.
    - **A picture of the user's own** is in the icons' list too: "A picture of yours…", a PNG or a JPG, 5 MB and 16 million pixels at most. It can have another for the second text (gear up, gear down).
      - **Its light takes the place of its black**; a see-through one gets it behind. It has no Data: nothing inside it is recolored. Its ring is a frame around the key.
      - **With no name it fills the key**, as its name is often in it. One that isn't square is whole, the light on its sides.
      - **SideStick keeps its own small copy**, so the user's file can move or go. "Back up everything" takes the copies, "Restore…" puts them back.
      - **The list shows them first**, found by their files' names. One that no profile uses has a "×"; the others say which profiles use them, so a click there never changes a key out of sight.
      - **Never in an exported profile**: many icon packs are sold and can't be passed on. On another PC the key shows its words, or the picture's name, never blank. The same file added there is the same picture: the key has it at once.
      - **One this PC doesn't have** is said in the Screen's window, orange, and in the profile's findings, yellow, each place a link. Switch on never stops for it: it's only a look.
    - How a look is drawn, its colors with no light and a game's own design: [IDEAS.md](IDEAS.md#a-keys-look-and-a-games-design).

**The example to test with**: a trim on the throttle's Rz, switched by the Loupedeck's key 12. Button 12: mode Trim, on then off at each press; Screen "Trim off".
Throttle Rz, in mode Trim: its curve and a Screen on Button 12, "Trim 12 %", its LED blue. **Nothing new needed**: one Screen per mode does it
(a condition can't read a mode, [C7](EDGE_CASES.md#conditions)). Switched off, the trim **stays where it was** ([M20](EDGE_CASES.md#modes)), as long as Default doesn't drive that axis
itself (tested). The recipe: [My trim on a Loupedeck's key, with its value](RECIPES.md).

**Not in it, for later**: a design per game, presets. **A see-through part on a strip**: the bar still seen through the
text's background; to play with on the device.

#### The keys as LEDs, to build

What's surest first, each step tested on the device before the next: the window may still change once the keys light up for real.
1. **The 12 keys are LEDs** (built), `key:9` to `key:20`, over the round buttons ([IDEAS.md](IDEAS.md#step-2-as-built-its-lights)) and **placed already** on the LED canvas, 4 by 3, with no groups, as those are.
   A Loupedeck set up before gets them at the next load (its round buttons go to their row under them; if the user moved one, they stay and the keys go under everything). So a mode's colors, LED actions,
   blinks, sequences, app signals ("All LEDs") and the device's own colors reach them with nothing new. A key with no Screen shows its number on its light. The finger's swap is gone. With it, for every LED:
   **the game beats a press** ([G7](EDGE_CASES.md#led-control)) and **a signal's blink shows what's under** ("The LED canvas", point 17).
   - The LED thread hands a key's color to the thread holding the port, as a round button's. **A new color redraws the whole key**, words included, **at once**: only the words wait for their
     20 pictures a second, or a blink would limp on a key whose number runs. To measure: the 12 keys on a fast blink at once (about 60 pictures a second; the port took 800).
   - **The brightness level isn't applied to a key's color**: its screen has the level already (`0x09`), it would count twice.
   - At Off a key is its white number on black, whatever its own colors (point 9).
   - **The screen's own colors are corrected** (`panel.rs`), by eye on a Live: it shows red as orange, orange as yellow, purple as blue and white too cold. Only what's drawn on the screen
     (the keys, the strips): the profiles, the window and the other lights keep the plain colors, the round buttons too. A color typed as `#RRGGBB` is corrected as well: it's shown as it was meant.
   - **What a signal covers** is worked out by the LED thread as it plays: a light that blinks shows its lit color in the signal's other half (in step with it, its dark half would hide the light for good),
     a sequence the step it's at. ▶ Show on the device plays a signal over the device's own colors.
2. **The Screen in the core** (built): the second text and the LED in it, one per key and mode, no text color, no conditions.
   - **Its LED plays as an LED action that's a toggle**: the second text's list its lines, the first's its `off`, the same ranks (so the first text's light gives way to any press but covers the modes' colors), clock
     ("The LED canvas", point 16). **One state for the text and the light**, so they can't disagree.
   - **It starts at its list's end** when it starts to show with no press (On, a mode entered, a zone already on), never a replay, its mode left and entered again included.
   - **Only the Screen that shows is lit**: the lights are worked out once it's known which one shows, after the LED actions, so among equal ranks a Screen's light wins on its LEDs.
   - A hat turns the second text as a button does, once a push. A device gone past its grace is back on the first text, as a toggle is off.
   - The file: `screen = { on = { … }, text = "Lights\noff", again = { text = "Lights\non", leds = [ … ] } }`, `leds` beside `text` for the first, or `led_preset` for both; `{ this_key = true }` as a target, as
     `{ all = true }` is; `background` on a strip only. The old form (`color`, `blink`, `held`, a key's `background`, a `when` on the action) is refused, each with what to write instead.
   - **0.9.2's Screens are converted as the file is read, for a grace period** (owner): refused, a profile made there wouldn't load at all. A key's background becomes its light, blinking if it did; the text's color,
     "While held" and its conditions go. **On a zone or a game's state, where 0.9.2 started them, a "While held" text becomes the second one**, over an empty first (the key's number, a strip's bar):
     always there, "Gear up" would show on a gear that's down. All of it is in `config/profile/old_screen.rs`, called in one place: **deleted two public versions later**, the old form is refused from then on.
   - **"This key" in any other light** (an LED action, a condition's light) is **its input's own light** ([G29](EDGE_CASES.md#led-control)): a Loupedeck's round button's or touch key's. So one preset serves many buttons,
     each lighting its own. A new LED action there starts on it. **Offered only where there's such a light**: a stick's lights are only addresses, which button one is on only its user knows. Brought elsewhere by a
     preset it lights nothing, orange in the editor, its hint saying so. Which devices have such buttons is this PC's to say, mounted at load as the calibrated rests are (`Profile::lit_buttons`), never in the file.
   - Two on one key in one mode (by hand, an import): [G27](EDGE_CASES.md#led-control).
3. **The window and its LED editor** (built; step 6 changes how the lights are reached), as the first sketch, [screen-light.html](gui/screen-light.html); its new piece (a picture per text) is on [the style guide](gui/style.html).
   - **The words are built**: "Show on" across the window, then a picture of the key per text, its words under it, 130 pixels where the key has 90. The second text's box unticked keeps its words and
     its light until the window closes.
   - **The picture is the key with that text**: on the light its list ends on, a blink blinking, else on what's under, the modes' colors then the device's own. A black picture would lie about a key that
     a mode colors.
   - The picture itself leaves the other inputs' lights out: they come and go.
   - **The LED editor is built** (point 8). **"This key" is picked on the small canvas**, the Screen's own key outlined, or above it: the key may be on another device than the one shown.
     Its Cancel puts back the light and a second text that a toggle preset ticked. "Edit for all" with a light on the first text makes the preset a toggle, or its buttons would never play it.
     The stack's line has a swatch per text, and the orange lines of an LED action (a preset missing or deleted, an LED out of the profile).
4. **The user docs** (built, after step 6: they show its window): the trim's recipe, the guide's [Loupedeck](guide/loupedeck.md) and [LED](guide/led-actions.md) pages, COMMANDS.md, the app signals' recipe and hint (a blink's dark half shows what's under).
   The Loupedeck page says why a key has a color nobody asked for: the gray line under "Background" names the mode or the device.
5. **Data and Ring are LEDs** (built), in the core and on the device, with today's text and number: Data colors the number, Ring draws a frame around the key. Tried from a file, before any window.
   - **Their addresses**: `key:9:data` and `key:9:ring`, beside `key:9`, still the whole background. On "This key": `{ this_key = "data" }` and `"ring"`, `true` still the background. Nothing to convert; an older SideStick can't read a profile that has them (the change log says so).
   - **Not placed on the LED canvas and in no group**: that's what keeps the modes' colors, "All LEDs" and the device's own away from them.
     A file can still name one there (a mode's color, the device's own, a group, an app signal): refused at load, as an address that doesn't exist.
   - The same ranks, blinks, waits and clock as any LED, each part on its own. **A blink's dark half shows what's under**: a lower light on that part, else the number in the words' ink, no frame.
   - **Black is "off", not a color, on these two**: the number back to the words' ink, no frame ([G33](EDGE_CASES.md#led-control)). An LED let go is sent black, as on every device.
   - The frame is 4 pixels wide from the edge of what the plastic leaves in sight, up to where the words may start; it goes on under the plastic.
   - The LED editor and the stack's line name them by their key: the name the user gave it ("Gear: ring"), else its button's ("Button 9: ring"), a round button's light the same ("Button 8"), never the address in the file.
   - The words' ink is worked out from the background only. The screen's color correction applies to all three.
   - A part with nothing to light: [G32](EDGE_CASES.md#led-control).
6. **The window's three lists** (built, point 8), as the sketch, [screen-looks.html](gui/screen-looks.html), without its "Look" row: the pictures on the left, each with its words under it, the lists on the right.
   The LED editor has a small picture of the key beside its title, as it is at the step open; in the sketch its cards are simplified.
   - The pictures are clickable and show the light pointed at: they're on [the style guide](gui/style.html), with the list and its search.
   - **A part is picked after its key**: on "This key" or on the key clicked last on the small canvas, "Background", "Data" and "Ring" under it. A key with only its data or its ring in the line is outlined there.
   - **Data on a key that shows no number in this mode** is orange on its line ([G32](EDGE_CASES.md#led-control)). On a text the window has no Data list.
   - **The window stays open while another action is saved under it.** An open editor finds its action by its input, its mode and its place in the stack, so another input's edit doesn't move it. **The Screen's own stack can**: an LED action above it
     (a touch key's on "This key") taken away whole by "×", a Cancel or Ctrl+Z moves it up one, and a stack of its input before its own that had only that action goes with it. The window follows: it knows its Screen by its rank among
     its input's Screens (`key_lights::Place`), which no light changes, and sends its next edits to the new place at once, before the view shows it.
   - Another input's action is edited from the view, which has the LED action of every stack in charge in this mode (`Screens::stacks`). Gone from the profile (Ctrl+Z on a new one), its editor closes.
7. **The looks** (point 11). resvg is measured on Windows, with the sending to the device: faster than what drew the keys before ([IDEAS.md](IDEAS.md#a-keys-look-and-a-games-design), point 7). Number and Text first, the same as today's, then Icon, Ring and Dial, then Bar and Graph, then a user's own pictures.
   - **One drawing for the key and the window** (built, `crates/draw`), Number and Text with it: an SVG of what the screen says and its lights, drawn by resvg, in the screen's own pixels for the device, as big as it's shown in the window.
     Before, the window drew its own, in another weight of the font. The device's correction of its colors (`panel.rs`) is given to the drawing, which passes every color through it; the window's keeps the plain ones.
   - **The fonts are Windows' own**: Segoe UI Semibold, and for a letter it lacks the first of a short list that has it, looked for once. Small words get a hair of outline, or they'd fade on the device.
   - **The looks are drawn** (built, `crates/draw/src/gauge.rs`), in the 80 × 80 pixels the plastic leaves in sight.
     - A ring, a needle, a bar or a graph that nobody lights is in the design's own green. One too close to the background's color gets a thin edge in the words' ink, **a colored number too**, on every look (under a contrast of 3).
     - **A Ring, a Dial and an Icon have a smaller title, higher up** (12 pixels for 15), so what's round sits near the middle of the key. With no title it's in the middle.
     - **A Ring light is the look's own ring** on Ring, Dial (its arc) and Icon (its circle), a frame around the key on the others, its inside corners a bit round. **Data** is the number with the needle, the bar or the graph's line, or the icon.
     - Its value away: a dash, no needle and no fill. Zero in the middle has a line across.
     - **The Graph's past is kept by whoever draws it** (`trace.rs`), 66 columns: the device's thread for the key. It starts as the key starts to show it and is gone with it (Off, another mode).
       **It's its value's, never its words'** (`Source`): a unit that loses its "s" at 1 doesn't start it again, two trims of one name are two graphs. Where an axis is and a game's value are the same in every mode; what the game gets and an amount are each mode's own. It moves on twice a second until it's a flat line, then asks
       for nothing. Its least height: 10 of the number's last digits, or a fiftieth of its value.
     - **48 ready-made icons** (`icons.rs`), from the [Material Design Icons](https://pictogrammers.com/library/mdi/) (Apache 2.0, in the release's licences page), under their own names in the file. No landing gear among them: a plane landing says it.
   - **A user's own pictures** (built, `crates/draw/src/pictures.rs`):
     - **The copy**: a PNG in `%APPDATA%\SideStick\icons`, 256 pixels on its longest side at most (10 to 30 KB), upright, nothing of what the file said besides (where a photo was taken). A file is known by what's in it, not by its name's ending;
       more than 5 MB or 16 million pixels is refused before they're read.
     - **The light in place of the black**: wholly behind what's darker than 3 % (a JPG's black is never quite black), not at all from 30 % up, blended between the two, so the edges stay smooth. With no light the picture is as it was made.
     - **See-through**: one with more than a quarter of it see-through has a shape of its own and keeps its black. Less is a finished picture with round corners: its black goes too, or its light would show in the corners only.
     - **Its place**: the 80 × 80 pixels in sight, 62 under a name. Read once and kept ready at the sizes asked for: 0.1 ms a key, the device's color correction in it, 0.5 to 2 ms the first time, on the device's own thread.
     - **Taken off the list, a copy goes to `icons\deleted`** and is still found there: an undo or a device brought back into a profile has its picture.
     - The folder's date is looked at once a second: a file put there or deleted by hand counts at once.
     - **The selected profile's are read as the app looks for those gone**, on its own thread: a damaged copy (zeros after a blue screen) is said before Switch on and the keys find them ready.
     - **A copy Windows refuses for a moment** (an antivirus on a file just written) isn't a damaged one: tried again a second later, said to be missing only once that lasts 5 s. A damaged or missing copy is written again when the same file is picked again.
   - **The window's "Look" row** (built, `screen_looks.rs` and `screen_looks_ui.rs`), between "Show on" and the pictures, in "Name and lights…" too; not there when one look fits alone (a button on a strip's part).
     - **Each picture is the key with that look**, its words, its value and its first text's light as they are now. Picked, **the words follow** from a look to another; a text's lines, a value's settings and an icon are back if that look is picked again
       before the window closes. Pointed at a strip's part, a look with no room there becomes the number, an icon its text.
     - **"From" and "To"** are on a game's number, on all its looks but the number. One alone changes nothing: a gray line says so. A wrong one is orange and the last good ones stay.
     - **The icons' list** is found by its words, in the user's language or in the file's. An icon with no name says its words on the stack's line.
     - **The window keeps its own past for a graph**, from when it opens, whatever the look: picked, it's there already. "What the game gets" and "Where it is" are two values, each its own graph.
     - **The parts of a round look are where they're drawn**: its ring is the ring, not the key's edge.
   - **The engine** (built, `crates/core/src/screen/look.rs`): in the file, beside a `value`, `look = "ring"`, `"dial"` (with `turned = "left"`), `"bar"` or `"graph"`, none for the number; `from = 0, to = 320`
     on a game's number. Beside a `text`, its name, `icon = "airplane-landing"`. A strip's part takes a number or a bar. Beside a saturation or a trim, `look` and `turned`. An older SideStick can't read a profile that has one.
     - **A gauge follows the number drawn**, not the value under it: it doesn't tremble either and asks for no picture of its own. So it moves by the number's last digit: a game's number that goes from 0 to 4 wants a decimal or two.
     - **Its scale**: an axis's 0 to 100 % or ± 100 %, an amount's ± its maximum, the user's two ends, or the one that grows. That one starts again from 100 at each On. Once under zero it's as far on both sides, zero in the middle.
     - **A zone's mark** is on a game's number and on an axis "where it is". On "What the game gets" there's none: the curve, the trim or the merge moves the number away from where the zone is.
     - **An icon this version doesn't have** is no error: its words show, or its name.
     - **A picture of the user's own** (`crates/core/src/screen/picture.rs`): `picture = "Master arm-1f3a9c2e"` beside a `text`, another one in `again` or none. Its name is its file's words, then a mark made from what was in that file:
       the same file is the same picture on any PC, two files of one name are two, and no name can point outside our folder. One this PC doesn't have is no error either: the key shows its words, or the picture's.
   - The key's picture is made on the device's own thread, as before, the window's on the window's, only when it changes.

*The three performance questions*: (1) yes, a Screen's LED per update as an LED action's: a benchmark profile gets some, lights on Data and Ring too with step 5; (2) no new thread, wait or I/O; (3) no budget change.

#### As built, before the light

The colors, the conditions and "Always" / "While held" are gone from what's below, with the steps above.
- **Two steps, each tested: the keys, then the strips.** The strips' timing is the part to try by hand.
- **Nothing in it names the Loupedeck** (the [Stream Deck](IDEAS.md#the-stream-deck-as-an-input-device) will use it): a device lists its screens (a button's or a strip's part, its size,
  whether it goes back to something of its own); the engine says per screen what it shows (a text, or a name with a value and its unit; its colors resolved, a blink, its seconds); the device's own thread draws it.
- **An output of its own beside `Outputs::leds`**, resolved after the axes (`axes`, `game_axes`), so it reads this update's. It fits any input, as an LED action does. Handed over only when it changes; a value
  counts as changed once its shown text does. **A screen is redrawn 20 times a second at most** (10 were "a bit low"). Touches come first, as today.
- **The display's margin** (none on an [axis moved by steps](#encoder-to-axis), which never trembles: its point 9): the number drawn stays until the value is 0.9 of its last digit away from it (12 stays from 11.1 to 12.9), then it's the value rounded. Tried on a made-up axis, 100 readings
  a second at the worst place: trembling by 0.3 %, it changes 1 time a minute instead of about 3,000; every number and both ends still show, one click of 1 % always does. Trembling by 0.5 % or more it
  still flickers: accepted (that much noise "starts to be a problem in its own way", the game gets it too). To tune on a devices.
- **"What the game gets" is the output's own value**, read after `drive_axes`: the ease, a value kept (M20) and another input driving it are in it. A merged axis: its own stack doesn't run, so the
  Screen sits on the merge's.
- **The number drawn is a whole number of last digits, kept in the engine** with its margin: no text made on an update. Its colors don't wait for the 20 a second.
- **A strip is always sent whole**, its bar and its parts in one picture: a part alone left a white line on the real device (`bar.rs`). A part with an empty text shows nothing, the bar stays.
- **Touching a strip for "Show on"**: press to find sees an axis that moved by 15 %, never where the finger landed, so the device's thread says where it did. Only "Show on" hears it: a finger
  brushing a strip lights and fills nothing else.
- **As built, the strips** (`loupedeck/strips.rs`, pure). In the file: `on = { device = "…", strip = "left", part = "top" }, stays_ms = 5000` (0.5 to 60 s; left out: the default time). What brings a part back is what
  the user sees change: its number, its words or its color. **A finger ends what showed**, so it doesn't come back as the finger lifts; what changed under the finger shows once it's off, for what's left of its
  time. A strip's part has no stack of its own under it, the strip's own axis included: its color starts from black. An empty text leaves the bar. Words change 20 times a second at most
  as on the keys, the bar follows the finger every 15 ms. A cable pulled and back: each part shows once again.
- **As built, the engine** (`crates/core/src/screen.rs`, `eval/screens.rs`). The top mode's shows, whichever input it's on. A number whose range isn't known is sized for 0 to 100 at least. An axis reads as the live output does; a game's axis resting at an end (a throttle) from 0 to 100. In the
  file, one table: `screen = { on = { device = "…", button = 12 }, value = "output", name = "Trim" }`.
- **Nothing under the plastic**: the device's cover hides a key's edges, and not evenly: about 4 pixels on the left and the top, 6 on the right and the bottom (measured on a photo of a Live from straight above: at an angle the plastic hides more on one side). So what a key shows is
  laid out in the 80 by 80 pixels in sight and centered there, the window's picture the same; the background and the ring go on to the edge. **Not on the strips**, tried and taken back: they don't need it and are "already small", so their bars and their three parts keep every pixel.
- **As built, the device and the window** (`loupedeck/keys.rs`, `screen/layout.rs`, `app/src/screens.rs`, `screen_editor.rs`). No thread of its own: the engine leaves each
  device's thread what to show, a lock and a wake, and that thread keeps it through a cable pulled and back. The words are placed by one function, for the device and the window's
  preview. Tried on the Live: a number running for 6 s asked for 1,118 pictures and drew 73 (at 10 a second). "Buzz on each key" is the
  device's (`buzz = true` in `bindings.toml`), followed at once while On. A new Screen on a game's value starts with that value's name above it.
- **A short dropout keeps what was shown** (D15). Gone: a value says "—", a text stays, back to its first one.
- **Screens pointed at a device that isn't in the profile** (removed or its last mapping deleted): **a finding, orange**, as for a button gone from its device, naming each place with its link. Switch on isn't refused,
  nothing shows there. Nothing is kept or added by itself: a device only pointed at isn't in the profile (`Profile::members`). A draft, as an add-on's: "{device} isn't in this profile, so these show nothing (add it on its card or change them):".
- An output reads as the app's own view of it does (centered or one-sided). The seconds are the device
  thread's: no engine update for them.
- An older build refuses a profile that has one: a line in the change log.
  A pattern of the motor can't be cut short; 118 never.
- *The three performance questions*: (1) yes, per update, conditions as any action's, so it goes in the benchmark profiles;
  (2) no thread, wait or I/O on the hot path, the pictures sent are counted already; (3) no budget change.

### Axis setup, as built

One axis action, in this order (O2): **smoothing** (`smoothing = true`, 150 ms, [a default time](#default-times), unless `smoothing_ms` says otherwise, on the raw input, O16) → **deadzones**
(ends per side, and a center band that can sit off-center, O14) → **curve** (linear, expo, through points; or
one per side, O17) → **invert** → **output limit** (`limit`, per side if wanted, O15). Centered or one-sided
range (O4). "80 % of the lever = 100 %" is the end deadzone; "full lever = 80 %" is the output limit (O15).

### Axis presets

The whole axis setup (centered or one-sided range, response curve, deadzones, inversion, smoothing) is one
object, an **axis preset**, that can be saved under a name and applied to any axis. One-sided axes (brake
lever: rest at a stop, 0 … 1) have no center deadzone (EDGE_CASES O4).
- **Linked by default**: an axis *uses* the preset; editing the preset updates every axis using it.
  A "detach" action turns it into an independent copy.
- **Where they live**: a global library (reusable across all profiles and games) and inside profiles.
  A global preset can be used or copied in any profile.
- Editing a linked preset shows where it's used ("used by 4 axes").
- **Never the same action twice in one stack** (every kind of preset; a macro twice is not how it runs twice, that's its repeat): a preset another
  action of the stack already has **on the same output** is grayed in "Load preset", "Already in this stack:
  only one is allowed", and the engine refuses that edit. The same curve on two vJoy axes is two outputs: fine. A macro has one
  output per stack, and a stack has one LED action. A file that already has one stays as it is, still editable.
- **Deleting a preset**: an ✕ at the end of each line of the axis
  editor's "Load preset" list, then a confirmation saying how many axes it affects, **over every profile** ("used
  by 5 axes in 3 profiles"). Every one of those axes, in every profile, keeps the preset's setup as its own copy
  (nothing changes on the stick), marked `was_preset = "…"`; the preset's file moves to `presets\curves\deleted\`
  (archived, not destroyed). A marked curve shows an **orange line in the stack**, "copied from deleted preset
  "…"", until its editor is opened. **A link to a deleted preset still loads from
  `presets\curves\deleted\`** (the newest copy when there are several), with the same orange line:
  the profiles' Ctrl+Z, the editor's Cancel, a removed device's archived stacks and a profile
  that didn't load can all bring a link back, and this one rule keeps every one of them, and any later path, on
  the same setup. Nothing on the stick ever changes because a preset was deleted.
- **Renaming a preset**: "Rename" while editing it for every axis, its name
  selected; OK or Enter. What a rename writes: "Presets by ID" ([Identity and names](#identity-and-names);
  only the preset's file, links go by ID, a profile that didn't load included). Not in Ctrl+Z, as a delete; the
  first write of the file this session keeps a numbered backup.
- **A preset missing at load** (its file removed outside the app, or a profile from another PC,
   replaces "the profile doesn't load"): the profile loads, that axis runs **straight**, and its line
  shows a red warning, "preset "…" isn't on this PC: straight until fixed" (the fix may be an
  edit, not only the file coming back). **"isn't on this PC"** for a missing preset of all three kinds (curve, LED,
  macro), in the editors, the stack lines and go / no-go alike (presets are
  PC-wide). Straight isn't how it was set up (a lever resting at its high stop would
  send full output at rest), so **Switch on is refused, "anyway" allowed after a confirmation**, as for an
  unplugged device (go / no-go). Go / no-go says **"Curve preset "…" isn't on this PC, used by:"** and lists each place using it (device · input), each a link to that input in the device view; the
  list shrinks as the user fixes them. Only when the file vanished outside the app: a deleted
  one still loads (above).

**A preset's condition, shared in a profile**.
The case: a "precision curve", one preset on six axes, each live "while A or B is held"; set up
six times today (an action with the preset and its own `when_any` per axis), six places to change.
- **The preset stays global and holds no condition** (a condition names devices: it's the profile's).
- **In a profile, a preset can carry one shared condition**: the first time a condition is added to an action using
  that preset, it becomes the preset's condition **in that profile**, stored at the profile level with its own
  internal ID, never shown or named. Under the hood a named condition, so
  buttons can reuse the machinery later ("conditions for buttons", FIRST_FLIGHT.md).
- **Linked when the preset is added, then saved as a link**:
  adding that preset **after another
  action** in a stack (the override spot: the last live action wins) links that action to the shared condition at
  once, nothing to set up. Added **alone or first**, it's added unconditional (the twist with the precision curve
  always on), and its own menu (a right click on the curve, under "Conditions…") offers **"Same as the other 6
  axes"** in one click (on the curve, not the card). The position only picks
  the default at that moment: the action holds the link in the file (the condition's ID), so reordering the stack,
  deleting the action before it or a child mode's "New stack" never turns a condition on or off by itself. The link
  is to the condition, not to the preset's name: a preset renamed or detached on that axis keeps it.
- **One or the other, never both** (as for a merge's stack): an action has either the shared
  condition or its own conditions. A stack's own condition still comes first, as everywhere.
- **Alone and conditional: a yellow warning**: when the link
  stays on an action left alone in its stack (the normal curve before it deleted, or moved after it), the axis eases
  to center whenever the condition is false, so the stick seems dead. Its stack shows a yellow line, as for an action
  that can never drive its output (C10): "centered unless A or B is held", with **"Use no condition"**, which drops
  the link for that action (one Ctrl+Z). Nothing changes by itself (A7). **Listed in the profile's list** too,
  as a yellow finding (as C14's zone that doesn't run there: it works as set, it may surprise), a link
  to that stack: "Stick · Y: centered unless A or B is held". **Off and On alike**: the profile's list follows edits made while On, for every profile finding (a broken
  condition, gone inputs too).
- **Shown in the curve editor**, as a footnote:
  "Conditional: A or B · same on 6 axes", in yellow; editing it from any of them changes all (one Ctrl+Z), like a preset's
  "used by". The stack shows only A7's yellow line.
- **One axis with another trigger**: "Use its own condition" in the curve's own menu (a right click on it,
  not the card's "···", so two curves with a preset on one output each have theirs): that action
  gets a copy and leaves the shared link (as "detach" for a preset).
- **Deleting the preset**: each axis keeps a copy of the curve (as today, `was_preset`) and its link to the shared
  condition (it doesn't depend on the preset). Nothing changes on the stick. The shared condition goes when no
  action links it any more.
- **Performance**: a benchmark profile gets one, used on 6 axes (40 in the crazy one). Worked out per linked action,
  not once per update (the engine's internals; replaces "once per update"): two button reads per
  axis, nothing measurable (the real-sized benchmark at 14 µs an update, as before), and the evaluator stays as it is.
- **As built** (`crates/core/src/shared.rs`):
  - **Kept once, copied on each action**: the profile holds the shared condition (`[[shared_condition]]`, `id = "c5"`,
    `preset = { id = "…", name = "Precision" }`, the curve preset by its ID, `when_any = […]`); each linked action holds its ID (`shared_condition = "c5"`, never with
    `when` / `when_any`: refused when read) **and a copy of its list**, kept the same after every edit. So the
    evaluator, C10, go / no-go and the zones a condition reads see a linked action as any other: nothing else had to
    learn about links. The file holds the list once. `preset` is left out once the preset is deleted.
  - **The editors never change a link by accident**: an axis editor's live edit keeps the action's link whatever its
    own copy says (it may be older than the link); its Cancel puts the link back as it was when it opened (a preset
    loaded then cancelled leaves no link).
  - **Emptied from any linked action** (every condition removed in the conditions editor): an
    edit of the shared condition, so every linked action becomes unconditional and it goes (one Ctrl+Z). "Use no condition" is the
    one-axis way.
  - **"Alone" (A7)**: no live axis action before it in its stack on the same output; a disabled one counts as not
    there (it drives nothing).

**A condition's light**.
The signal wanted is "the precision curves are on", and that is a condition.
- **Every condition can carry an LED action**, its "light": an action's own conditions, a stack's and a shared
  condition alike. **None by default**: a condition lights nothing until the user gives it a light (room to grow).
- **Lit while the condition is true**, nothing else:
  not "while a linked curve really drives its axis". When it turns false the LED falls back
  as after any LED action (the mode's colors, the profile's, the baseline). A condition reading a device gone or in a
  brief dropout: its light follows the condition's value as C5 gives it.
- **The same LED action as a stack's** (its lines, targets, groups, blinks, sequences: "The LED action as lines",
  below), with "while held" read as "while true". Set in **the conditions editor** (GUI point 5), the one editor at
  every level: a "+ Light" under the list, beside "Now: …", opening the LED action editor over it. On a shared
  condition it's the shared condition's: set from any linked axis, it's the same light for all (one Ctrl+Z), and it
  goes with the condition when no action links it any more.
- **Where it sits among the LEDs**: like a live button's LED action, over the modes' paint and the baseline. Two
  holders of one LED: the existing rule, the last live one in profile order (a condition's light at the place of what
  carries it; a shared condition's at its last running linked action: "As built", below).
- **A true condition in a false container: light off** ([C17](EDGE_CASES.md#conditions)): no light
  while what carries it doesn't run (its stack not live in this mode, its action disabled, its stack's own condition
  false). A shared condition stays lit while any linked action runs.
- **Performance** (the three questions): (1) per update, one LED pick per lit condition; the condition is computed
  already (a shared one once for its light, its linked actions as today); a benchmark profile gets a lit shared
  condition. (2) No thread, wait or I/O on the hot path: the LED thread as today. (3) The budget doesn't change.
- **The "Press" list only**: "while true" has no press or release, so a
  light has no "Press again", toggle or "On each press". **The same LED action editor, those parts hidden**:
  it looks the same. The file keeps only what a light uses (a stored part that
  does nothing is a trap for a hand edit).
- **The last condition gone takes the light**: "+ Light" shows only with at least one condition;
  removing the last one removes the light too, one Ctrl+Z brings both back (as a shared condition emptied goes).
- **LED presets: linked as a button's**: Load preset links
  it, "used by" lists the light, "Edit for all" changes it. A light plays only a preset's "Press" list: a preset with
  a toggle or "Press again" still works on a light, those parts ignored, the editor saying so in a note (refusing them would let a button's "Edit for all" break a light). **Built after the light itself**, in its
  own step (the preset store links actions only today).
- **As built** (the engine's internals):
  - **File**: `light = [ … ]` beside the `when` / `when_any` it belongs to (a `[[stack]]`'s, a `[[stack.action]]`'s, a
    `[[shared_condition]]`'s), its lines written as an LED action's `leds` (targets, color, blink, sequence,
    `wait_ms`). Refused on no condition, and beside `shared_condition` (the shared one's light is in its
    `[[shared_condition]]`). `docs/examples/profile.toml` has one.
  - **Kept on the condition list** (`Conditions::light`), so a linked action's copy of a shared condition carries its
    light like its list, and every edit of conditions carries it. A shared condition's light is so lit per linked
    action while that action runs: "lit while any linked action runs" follows, and among holders of one LED it sits
    at **its last running linked action** in profile order (replaces "its first linked action" above: the same look
    either way, only a blink's phase could tell).
  - **Played or settled**, as an LED action's press: turned true while what carries it runs, its list plays from the
    start; true at a start (the first step, a new profile, a mode entered while true, its stack or action starting to
    run while true), its list's end at once (the gear lever's rule, "The LED canvas", point 16).
  - **Everywhere an action's LEDs are listed** a light is too: the profile's LEDs, go / no-go's gone groups, a group's
    uses (counted with the actions) and delete (the group leaves the light's lines; a light left with no target goes,
    its condition stays), the "no fallback color" warning (a light has no `off`), the parked stacks' sequences.
  - **Performance**: the benchmark's shared condition has a blinking light (on 6 axes, 40 in the crazy profile): no
    change measured against `main` (real-sized, 23 to 27 µs one input per update, within the run's noise).
  - **A light linked to an LED preset** (step 3): `light_preset = { id, name }` in place of `light`
    (not `led_preset`: an LED action's own conditions can carry a light, so both keys can meet on one action), never
    beside its lines; `light_was_preset = "…"` beside a copy left by a deleted preset. Kept on the list too
    (`Conditions::light_preset`), so a linked action's copy carries its shared condition's link. The preset store
    links a light as one more holder (`preset_store::LightAt`: a stack's own conditions, an action's own, a
    `[[shared_condition]]`'s; a linked action's copy is never a holder, it follows by `sync_shared`): mount, Load,
    Detach, "Edit for all", delete (a marked copy, nothing changes on the device), rename, "used by" (a shared light
    counts once). A light takes only the preset's "Press" list (`lines`): its `off`, toggle and "On each press" are
    the buttons'. A preset missing on this PC: the light stays dark, an orange line names its place. "Save as preset"
    from a light makes a preset with its "Press" list only.

**As built: presets as plugins.**
- **One file per preset**, in `%APPDATA%\SideStick\profiles\presets\curves\` (`docs/examples/preset.toml`; in `presets\` itself until 2026-11-14, moved there at the first launch):
  an `id` (its UUID, fixed for life: "Presets by ID"), its name and the axis settings, nothing else. The library is these files; a profile's own setup is its "copy".
- **Used by reference**: `preset = { id = "…", name = "Soft pitch" }` on an axis action (by its ID, the name beside it), with nothing else about the axis next to it
  (not even invert: a preset is used as a whole, A3). It's mounted when the profile loads; a missing preset
  leaves that axis straight, with a warning (above).
- **Edit = the whole preset, for everyone using it.** To change it for one profile: **copy** it into the
  profile (`preset copy`). A copy can become a preset again (`preset make`), which **retrofits**: every axis
  with exactly that setup is linked back (in the same profile at once, in the others with `--link-all`).
- `presets` lists them and where each is used; `check` says, for each preset a profile uses, where else it's
  used. In the GUI: the "global preset: edit or copy?" question, shown like an inherited stack (M5).

### Timing

No delay / timer container. Timing is a parameter inside behaviors:
- **Pulse** (a button behavior): turns an input change into a press of fixed length, then release.
  Main use: latching toggle switches (e.g. throttle flip switches) driving in-game toggles that expect a press,
  in both directions, so the game stays in sync with the physical switch. Also: a quick tap doing an
  in-game "hold for X ms" action.
- Macro step waits, long-press and double-tap thresholds, repeat rate.

Every duration has an app-wide default **and can be overridden per button / per mapping**, as an
**advanced user option** (hidden unless asked for). Vendor tools (e.g. Virpil's) only have one global
setting, which is bad design: in practice only one specific button in one game needs a different timing.
No presets for timings: they are case-by-case edge settings, set per button.

Hats: a kind of their own, built end to end ([Composable inputs and actions](#composable-inputs-and-actions)), but
no hat-specific converters for now ("a hat as 4 buttons": maybe-later, IDEAS.md).

## Conditions (core)

Second priority right after plain remapping (milestone 2), and part of the data model from the start.
Guiding principle: **no monster profiles.** A per-game profile is the easy answer to "different game"; conditions
are for combinations inside one game, not for nested-condition nightmares.

- **What a condition checks**: a button is held / not held (physical or virtual), a hat points one way, a zone is
  on. **Never an axis range** (a range is always a zone, with its hysteresis): a file from before
  with `in` or `merge` in a condition is refused at load, its message saying to read a zone (no users yet, our own profiles converted by hand).
  - "A mode is active" (anywhere in the stack): **kept in the data model, not exposed yet**, until we feel the
    need. Usage guide if it comes: modes for context, conditions for combinations.
  - State variables: parked (EDGE_CASES C8); toggle modes, toggles and conditions cover the use cases.
  - Not conditions: "device connected" (an offline device's mappings are dead anyway), "game active" (that's
    profile switching).
- **Where**: on an action, and on a whole stack. **A stack condition takes priority**: if it's false, nothing in
  the stack runs, whatever the actions' own conditions say.
- **Combining**: a list of conditions with **ALL / ANY**, plus **NOT** on each. No nested groups for now; we'll
  see in use.
- **Release follows press**: a release always goes to whatever action got the press, even if the conditions have
  changed since (EDGE_CASES C1).
- **Axis handover**: when a condition (or a mode change, or a live edit) changes which mapping drives an axis
  output, the output **hands over to the next mapping** with an **automatic ease** over a short time
  (global setting), so values never jump (e.g. precision curve on / off). Only handovers are eased, never
  normal movement.

Details:
- **Who drives an axis output**: the **last** action, in profile order, whose conditions are true and whose
  input is live. So a conditional mapping placed after the default one takes over while its condition holds
  (no NOT needed on the default). Buttons are still OR'ed (O1).
- **Nothing drives it**: the axis **eases to neutral** (center; the low end when every mapping to it is
  one-sided) over the handover time. That includes a device going offline.
  **After a mode change it keeps its value instead**: one rule for every axis
  output, vJoy and games, entering a mode or leaving it. The new mode drives the axis: it hands over, eased. It
  doesn't: the value stays until something drives it again. We can't know what the user wants, so nothing is guessed
  from the axis or the kind of mode. Why: a stick remapped by a held mode (roll, then strafe) must not stop the
  roll. What it costs: [M20](EDGE_CASES.md#modes). Off, a profile switch, a lost device and a condition turning
  false (C9) ease to neutral as before. As built: it's a mode change when the stack that drove the
  axis is no longer in charge; an ease under way goes on to where that lever was; the device of a kept axis lost
  lets it go too; a live edit keeps it as long as that stack is there.
  **Back in the mode that drove it, its condition decides again**: false by then, the
  axis eases to neutral, as if that mode had never been left.
- **A game's axis is sent only once something has driven it**: a mixture mapped
  only in a mode that isn't active at Switch on is left alone, instead of sent at 0 %, which stops the engine. Its
  first drive starts at the lever's position, not eased from its rest. vJoy stays as it is: its axes always show
  some value.
- **Handover time**: 150 ms, [a default time](#default-times) in `settings.toml`.
- **Hats follow buttons** (C1): a hat pushed while its conditions were true keeps its action until it's back
  to center.
- **Hysteresis** (C3, Z3): a zone turns true inside its range, and false only once
  the axis is a little beyond it: 2 % of travel on a centered axis, 1 % on a one-sided one (the same physical
  distance).
- **Offline device** (C5, replaces "strict"): during a brief dropout a condition reading it keeps
  its last value; once the device is gone, its input reads its rest state (released, outside the zone) and the
  condition's own settings apply on that (a "not" of it is true), as a broken condition (C13). An empty list counts
  as true. Brief dropouts and gone devices: D15, D16, "Offline devices, as built" below.
- Conditions read buttons, hat directions and zones (an axis or a merge through its zones:
  conditions editor, GUI point 5). Virtual inputs are computed from physical
  axes only, so a condition can't feed its own source (C4, Q2); macro loops are refused by `check` (Q1).
- **File format**: `when = [ … ]` = ALL, `when_any = [ … ]` = ANY, on a `[[stack]]` or a `[[stack.action]]`:
  ```toml
  when = [
    { device = "…", button = 3 },                  # button 3 held
    { zone = "z3" },                               # zone z3 on (an axis range is always a zone)
    { device = "…", button = 4, not = true },      # button 4 not held
    { device = "…", hat = 1, direction = "up" },   # hat 1 up (a diagonal counts for both its sides)
  ]
  ```

## Modes

Two separate topics: what a mode **is** (definition) and how you **enter** it (switching).

### Mode definition

- Modes form a **tree**: every mode has a parent. A mode created without one gets the built-in
  **default mode** (the root) as its parent.
- A new mode **inherits everything** from its parent. In the UI, inherited stacks are shown dimmed, tinted
  with the color of the mode they live in ("Device view", the inputs), so it's clear what the mode really changes.
- Editing an input in a child mode asks: **inherit** (start from a **copy** of the parent's stack) or
  **start fresh** for that axis / button in that mode. Once edited, the child's stack is independent: later
  changes to the parent don't reach it (EDGE_CASES M7). Inputs not edited keep inheriting live.
- Modes are **small, contextual deltas**: a few buttons, a few curves. Example (Star Citizen): "missile mode",
  where the trigger fires missiles instead of guns and a 5-way hat selects missile type and quantity. A completely different mapping is a new profile,
  not a mode (unlike QMK, where layers often redefine everything).

### Editing in modes (UI)

General principle: **things are inherited until the user asks for a copy.**
- **Inherited stacks are visible but read-only**: in Missile, an input without its own stack shows the stack
  of the mode it comes from, dimmed in Combat's color, labeled "from Combat".
- Editing it offers: **override in this mode** (copy the stack, edit the copy), **start fresh**, or
  **go to the owning mode** and edit it there.
- **You only ever edit stacks of the mode you're in.** Never "edit the parent from the child".
True in Off; while On, stacks are edited wherever they live. See "GUI",
  "Editing across modes, Off vs On".
- **Presets** show as a badge inside a stack ("precise pitch · used by 3 axes"). Clicking it opens the preset
  editor, which always lists where the preset is used, whatever mode you came from. Copying a stack keeps
  its preset links; "detach" makes an independent curve.

### Mode switching

Any switch type can target any mode, or a **relative target**:
- **Go to parent mode**: goes to the **active mode above / under the current one**, which is not necessarily
  the mode's defined parent in the tree (the tree only drives inheritance). Example tree:
  `Default → Flight`, `Default → Combat → Missile`.
  - In Combat, switch Missile on (overlay). While in Missile, the base switches to Flight.
    "Go to parent" → **Flight**, not Combat.
  - Same, but the base switches to Default. "Go to parent" → **Default**.
  - Odd case: Missile entered by a hard switch from Default, so nothing sits under it.
    "Go to parent" → back to the mode active before, **Default** (not Combat, which was never active).
  - Nothing to go back to: does nothing.

Switch types:
- **Hard switch**: latched, stays until another switch.
- **Temporary switch**: active while the button (physical or virtual, e.g. a zone button) is held.
- **Toggle switch**: press once on, press again off.

**Overlays pile up**: a new
overlay covers what's under it, a mode at its own level included, newest on top; once it ends, the next one still
held shows again (Alt held over a latched Missile: let go, Missile is back). A covered overlay stays active and
applies like inheritance: its stacks (and LEDs) wherever the ones over it have none. A mode can sit over whatever is
active under it, even if that isn't its declared parent (Missile over Flight). "A mode is active" (for conditions)
means anywhere in the stack, covered included. The tree keeps driving inheritance and the editing view; at runtime
the engine walks one search order, top to bottom.

Active modes form a **layer stack** (like QMK keyboard firmware):
- one **base layer**, chosen by hard switches
- **overlay layers** on top, from temporary / toggle switches. An overlay applies only that mode's own changes.
- Example: B2 (inherits from B1) is held, so the stack is `B1 + B2's changes`. Hard switch to A1: `A1 + B2's changes`
  (only B2's own changes, B1's are not carried over). Release B2: `A1`.
- Between overlays, the parent mode is master: releasing a temporary / toggle parent ends its child overlays.
- **The input that started an overlay always ends it** (release for temporary, switch off for toggle), whatever
  the active stack says, so a mode can't get stuck (EDGE_CASES X2). **A temporary mode held by several inputs** (each with
  its own temporary switch to it) ends when the last lets go (EDGE_CASES X13).
- A hard switch only changes the base layer and never ends held overlays (EDGE_CASES M4, X1).
- Reference example (Star Citizen): base modes *flight* and *combat*; *missile* is a child of combat, switched
  on as an overlay. You win the fight and hard-switch back to flight without switching missile off first:
  the base becomes flight, **missile stays active until you switch it off**. Why: inputs with physical on / off
  positions (a toggle switch, a detent) must stay in sync with the mode they control. Ending the overlay
  behind the user's back would leave the switch "on" with the mode "off".

One input's action stack can do several independent things (e.g. clicks to the game + a temporary mode).
Modes and conditions read inputs directly, never vJoy outputs.

Edge cases: see EDGE_CASES.md, "Modes".

### Modes, as built

- **File format**:
  ```toml
  [profile]
  name = "Star Citizen"
  start_mode = "m1"            # optional; default: the default mode ("m0")
  next_id = 3                  # the next hidden ID the app gives ("Identity and names")

  [[mode]]
  id = "m1"
  name = "Combat"              # parent: the default mode, when not given
  [[mode]]
  id = "m2"
  name = "Missile"
  parent = "m1"

  [[stack]]
  mode = "m2"                  # the stack belongs to that mode; default: the default mode
  from = { device = "…", button = 1 }
  [[stack.action]]
  to = { vjoy = 1, button = 2 }

  [[stack]]
  from = { device = "…", button = 5 }
  [[stack.action]]
  switch = { temporary = "m2" }   # or { hard = "m1" }, { toggle = "m2" }, or "parent"
  ```
  A switch is an action like any other, so one button can send a click and switch a mode (M1).
- **Start mode**: when a profile becomes active (at `run` start, or switching games), its base layer is its
  `start_mode`, or the default mode; no overlay, nothing remembered from last time (EDGE_CASES M10).
- **Switch inputs**: buttons (any button, including those vendor firmware makes from an axis or a 4-way) and axis
  zones. Hat directions: not yet.
- **Which stack an input uses**: the top overlay that has a stack for it (an overlay brings only its own
  stacks), else the base mode, else the base mode's parent, and so on up to the default mode. An input with
  no stack anywhere does nothing.
- **Shown in `run`**: the status line shows the active modes (`Combat + Missile`), and each change prints a
  line.
- **Follow the physical inputs** (a baseline for the whole app): at runtime, stay as close
  as possible to the state of the physical inputs. A switch already on when a profile starts counts as pressed,
  so a temporary mode on a 2-position switch starts on if the switch is on (EDGE_CASES M11).
- **Rules checked by `check`**: a mode switch is the last action of its stack, one per stack at most; a mode no
  switch turns on (and not the start mode) gets a warning. `check` lists the tree and the start mode.
- **One button, two modes**: a button that alternates two base modes is one stack per mode, each with a hard
  switch to the other (in Combat: `{ hard = "Flight" }`; in Flight: `{ hard = "Combat" }`). Tested on a
  WarBRD, also under a held overlay.
- **"A mode is active"** is a condition in the model (C7), not in files yet.

### The game state layer, as built

The design is IDEAS.md "The game state layer"; what was built:
- **A config is a mode**, in a layer of its own
  between the default mode and the user's modes: a user mode beats it (the engine's search order: the overlays, the
  base mode and its parents, the config in charge, Default). Flat: its parent is Default, nothing inherits from it, no
  switch targets it, never the start mode. One set of names with the modes. On screen a config is **"a game state"**.
- **The file**: one `[[game_state]]` per config, in their order (the priority, the top winning when two match): a
  mode's `id`, `name` and `color`, its `leds`, and **`used_for`, its entries**. An entry is the game's state values
  that must all be true together; the config is used when any entry matches. One value: `{ game = "msfs", state =
  "category", is = "helicopter" }`; several: `{ game = "msfs", is = { category = "airplane", engine-type = "piston"
  } }`. One game per entry, each state once; an empty entry or `state` beside a table is a problem at load, never an
  entry that always matches. A one-value table is written back in the short form. Its stacks say `mode = "<its id>"`
  as a mode's do.
- **The pick waits 250 ms** before it's taken (EDGE_CASES M17); a game closed drops its config at once. After any
  mode change the next step comes at once, so a zone of the new mode is one step late, never "until something moves"
  (M18).
- **Editing** (the engine): the mode edits take a config (rename, color, delete with its question); a config's
  own: add (last, its color written down), move (the priority), set an entry (named by its content; two the same are
  one, none left removes it). Moving or deleting one renumbers every reference.
- **The GUI** (sketch [game-states-tab.html](gui/game-states-tab.html)): **Modes | Game states**, two tabs at the top
  of the actions page's left column, each with its gear ("Game states" only with an add-on in the profile or game states made already); the tab follows the mode looked through. A config picked is
  a lens as a mode is (that config over Default, Edit / Copy / New); under its name its first entry ("Airplane
  piston 2 +1 more"), all of them in its tooltip; no note under the list (the editor's hint says the order is the
  priority); while On the config in charge has the background. **The the test
  (2026-12-16, four rounds, passed)**:
  - **An entry's words**: its values in the add-on's list order, the broadest first (MSFS declares its
    category first, then engine type and count: "Airplane piston 2"); a value other states have too ("yes", "on",
    "helicopter") says its state's name, after a comma: "Airplane piston 2, On the ground yes" ("Yes" alone said nothing
    of "on-ground"), unless its add-on marks the state `plain` (`addon.toml`; MSFS's category: "Helicopter", the engine
    type's "Engine type helicopter": the rule stays the add-on's, SideStick game-agnostic). The add-on's
    names are shown, not its keys: "Engine count is 2".
  - **What only picks a game state stays out of the actions page**: a state its add-on marks `game_states_only`
    (MSFS's category, engine type and count) isn't in the add-on's list of inputs unless a stack reads it; the
    add-on's card says its game's `short` name ("Add-on for MSFS 2020").
  - **The add-on's stripes** say "the add-on's part": the Game states column's background, the game state in charge and
    the entries true now in the editor (lit in its color too), the add-on's part of the location bar. Not the editor's
    card.
  - **The location bar's right side**, whenever the profile has game states: "Microsoft Flight Simulator telemetry ›
    Twins", the game state in charge while On, "Default" while Off or when none matches; a bar in its color on the right
    edge, symmetric to the location on the left. **While On, each add-on the profile reads takes the add-on's place
    there, by its short name and one word**:
    "MSFS listening › Twins", **listening** in green while its game sends, **on hold** in gray in its menus, loading or
    paused (normal and frequent: no alarm), **orange** only for a failure or the game closed while the profile reads it,
    the card's line on hover ("… is in its menus"); shown
    **without game states too** ("MSFS listening" alone, no color bar), on every device's page. The card keeps its gray
    quiet line. Several add-ons at once: side by side for
    now, the rest decided when two can run together.
  - **The devices list stays at the left column's bottom**, in both tabs.
  - **No "set as default" game state**: the Default mode is the fallback when none matches; the order is the priority.
  - **The Game states editor** (the gear): a floating card of a fixed size (as Settings: the window less its margins),
    its list and its side panel scrolling inside; the list in order (drag one onto another to move it there), the one
    in charge lit; the side panel a mode's plus **Used for**, one line per entry with a pen and a bin, the true ones lit;
    "In charge now", or "Matches now, but Twins comes first and matches too: it's the one in charge." (a higher one
    matching took over and nothing said so). **The pen** opens the conditions editor's entry variant: one row per value
    with its live state, "+ Condition" listing the add-ons' states only (one game, one value per state), "Now:", Done;
    no ALL / ANY, Invert, light or Ctrl + press. With no add-on installed "+ Add…" is grayed.
- **Not yet**: "Hornet is active" as a condition (C7: "mode is active" isn't in the files nor the GUI yet); the session
  log naming the entry that matched; the tab's walk (once the module works as wanted).

## Engine states: Off / On

A 2-state switch, always visible:
- **Off**: do nothing. vJoy outputs back to rest, buttons released (fail-safe state). Rest is each axis's
  own, by its calibration (below): a lever at its low end, a stick in the middle; a clean Off lets the buttons and keys go at once and
  glides the axes there over 150 ms, a crash writes rest at once.
- **Why rest: Off is a logoff routine.** While Off the devices may be used for something else and a lever left anywhere, so no
  position is kept: everything goes to idle, as for a lost device. **Switch on reads where each lever really is**, touched since or not.
- **The calibration alone says where an axis rests** (`AxisCalibration::rest`), by its kind and its rest zone together:
  - Springs to the center: in the middle. Springs to an end: at that end.
  - Stays where it's left: **its rest zone decides, if it has one**. In the middle (within 10 % of it: a throttle with a reverse): in the middle.
    Against the high end: there. None, or a notch on the way (an afterburner's): at its low end (a throttle).
  - The calibration's results are trusted as they are: the user corrects the kind and the zone there.
- **Every mapping follows it, made before or after, in every profile** (`axis_rest.rs`): slipped into the profiles at load and at the
  calibration's Apply, as the devices' LED groups are, never a copy in the file that counts. While `bindings.toml` doesn't load (a typo by hand while On), the last ones read well still count, as everything else in it: the
  devices keep their names, calibration and LEDs. **It's a red toast** (its line and why, a link to the file), turned green once the file loads
  again, never a text over the page, **and a red card at the top of the doctor**, above Last session and drawn as its card (the file is what's broken, not a device). Broken after a good read, it
  never blocks Switch on. Started with it broken, no device is known: that toast alone, none is called missing, the doctor's Devices line waits for the file and Switch on is refused. A copy taken when the mapping was made went stale:
  a rest zone added later changed nothing, with nothing to say why (the owner's test).
  - **Its rest**, a curve or not: 0 % for an axis resting at an end, what the mapping gives in the middle for one resting there.
    Two mappings on one output: the rest nearest the middle.
  - **Its Range**, while it has no curve, no deadzone and no limit: what the game gets is then the same at both Ranges. The editor shows it
    grayed, "calibration" beside it. A mapping with one of these keeps the Range it was drawn on, the user's to change. So does an axis something else
    counts from: one in a merge or under a saturation. There the hints say only how it counts (from the middle or from one end) and that its rest is its calibration's:
    Range moves it no more.
  - **Inverted isn't followed**: it changes what the game gets. Only a new mapping of an axis resting at its high end starts Inverted, else it
    would read 100 % at rest.
  - A merge rests at its low end when both its levers rest at an end, in the middle when both rest there and it counts from there. How it adds
    up never changes by itself.
  - **Not calibrated, skipped or ignored: Range says the rest**, one-sided at the low end, centered in the middle. A new mapping starts centered.
  - **The same everywhere a mapping is made**: the pre-map, "+ Add" (vJoy or a game's axis), `passthrough`. Two levers nothing maps yet, merged: the
    merge rests at its low end if both do.
  - A preset brings its own Range, a part of an axis rests at its low end. [E8](EDGE_CASES.md#engine-states-off--on)
  - The same rest at Off, for a lost device (at once), in a crash or when a condition turns false. A game's axis
    rests where its add-on says ([K11](EDGE_CASES.md#output-risks)), whatever its Range.
- **The words**: "On" and "Off" capitalized when they name the state, as the
  switch shows it; what Off does to vJoy is "back to rest" everywhere, not "back to the middle" (a one-sided axis
  rests at its end).
- **On**: mappings active **and** every change applies live: live tuning, live views, press to find.
  The window costs next to nothing (measured), so there's no lighter "playing only" state.

**At launch**: starts **Off** with the **last used profile**, until the doctor's
startup choices ([Settings](#settings-in-the-cogs-overlay-or-where-theyre-used)) bring a start On; `gui --on` or start in
tray switches it On at once. Once On, it switches automatically when a linked game comes to the foreground.

Switching state, or switching profile, must never crash or need a restart (JG's main pain point).
The engine runs on its own thread; the UI sends it complete new configurations, swapped in atomically.

### Live tuning

While On, any change (curve, deadzone, mapping, condition) applies instantly while the game runs.
(A/B comparison is a later idea, see IDEAS.md.)

**As built**: the GUI sends the controller
the whole edited profile; the controller checks it (as a file would be read), saves it and, while On, hands
it to the engine through a lock-free slot (the latest only), taken between two updates. The engine moves the
state across with `Evaluator::edit_profile`: stacks matched by input and mode, actions by kind and target (a
button's setup too), so toggles, presses, zones, smoothing, LEDs, running macros and the active modes (by ID; a
deleted one falls back to its parent) stay; a matched axis action drives on with no ease (a curve tweak shows at once); an axis the old profile drove and the
new one doesn't eases back to its rest over the handover's 150 ms, a one-sided one to its low end, and stays there (
at a profile switch too). An edit driving a vJoy device not taken at switch-on is refused with a notice (a write to it would stop
the engine). Saving: the first write of a profile in a session keeps the version before as its newest numbered
backup, later ones are plain safe writes (a dragged curve would push the whole backup history out). A backup that
fails refuses that save and is tried again at the next one; a file changed on disk (a hand edit) gets a new backup at
its next save, and an edit made on home's copy of a file changed on disk since is refused ("changed on disk
meanwhile"), the file read again, so the edit is made again on it. `bindings.toml`
keeps its numbered backups the same way, and the engine changes only a device's fingerprint in it, never its whole copy
(A3). A rename refused for a moment (antivirus) is tried again for about 200 ms; undo / redo
in memory, 200 steps per profile (Ctrl+Z / Ctrl+Y). While On, a profile saved by hand
reaches the engine the same way.
Two more rules: backups rotate only on a profile's first
save in a session, and an edit driving a vJoy device not taken at switch-on is refused with a notice.

## Device health (calibration and diagnostics)

More "device health" than calibration in the strict sense: the
doctor watches how devices behave, and the user fixes what can be fixed with one guided setup.
- **The goal**: do the job well enough that the user needs the vendor's app (VPC software and the like) only for
  firmware updates, not for deadzones or calibration as well.
- **Per device, not per profile**: a worn pot or a sagging stick is a fact about *this* physical unit, so its
  settings live in `bindings.toml` next to the device (per machine), never in a shareable profile. A friend using
  your profile doesn't get your stick's wear. One extra step between the device and the profile (device → device
  settings → profile); the mapping model doesn't change. **A device swapped for another unit**:
  the **calibration is the unit's**,
  kept under its serial; the **LED layout and names are the model's**. The profile's slot follows the unit plugged in
  (the mappings stay); a new unit of the same model inherits the LED layout and shows "Axes to calibrate"; a unit
  coming back gets its own calibration again **without a question** ("Setup from before restored", a quiet note).
  Nothing listed, nothing forgotten, no expiry (a few lines per unit). Without a serial (or one shared by every
  unit) a swap can't be seen: the same unit for us, live health's "Measure it again?" catches it (H11). Another
  model: no LED layout carried, "LEDs to set up". **As built**: the new unit
  takes the place only while Off, at the device scan, and only when **exactly one** device of that model is offline
  (several: no guess, a card of its own; a place marked "Not used" is never taken); **a quiet gray note** says it,
  "Took over the place of [device]" or "[device]: setup from before restored". Plugging a second identical stick
  while the first is away takes the first one's place: accepted, rare, and the note shows it. **Stored**:
  `bindings.toml` files a calibration under `[[unit]]` (vendor ID and
  serial), not under the device; a device without a serial, or whose serial another place shares, keeps its
  `[device.axis]`; a file from before is moved over on its next write. A
  place leaving (removed, rebound) parks its calibration only under the key it was filed under, so a shared
  serial parks nothing; a place's own unit wins at write and every `[[unit]]` key read counts for "listed twice"
  (else another unit's calibration came back as the place's); a place without a serial pointed at a device with one
  keeps its calibration.
- **Axis calibration, one guided setup** (EDGE_CASES H1):
  - **Ends**: "move every axis to its limits" sets where min and max really are (a stick that never reaches 100 %
    or overshoots).
  - **Rest band** for centered axes: let go from each side a few times; where the stick settles from each side
    makes the band, its middle the true center, and each half is scaled on its own. For a stick that rests off
    center or at a different spot depending on the side (a Virpil Z-extension putting the mass off balance; the
    WarBRD resting at a slight angle). Then the profile's deadzones can be symmetric again.
  - The band's margin (how much wider than measured) is small, adjustable and kept on the device with the band; past
    the band, a straight line to the end, and any softening is the profile's curve (H2, replacing
    "the curve leaving it is the device's": "The doctor" point 9, step 4).
- **Drift and odd behavior: detect and inform, never auto-apply** (a held throttle or a long held turn
  looks just like drift). The doctor watches off the hot path (about once a second, its own thread) and proposes;
  the user confirms (H3).
  - An axis whose rest point moved since its calibration (a mini-stick drifting): the doctor proposes to re-measure.
  - **A button that flickers** (a badly set hall sensor stuck between two states: the WarBRD's button 25 once did
    it, many changes a second, far faster than a hand): **a diagnostic only, no fix of ours** (working around
    a bad sensor isn't our responsibility). The doctor names the device and button, says what it could be (the
    sensor's setting in the vendor's app, the sensor itself) and to contact the vendor if that doesn't help. The
    input side keeps a change counter per button for it (one addition per change; in the benchmark).
- **With Windows' or the vendor's calibration**: ours on top; the doctor warns when both are set (H5).
- **Health findings never block On**: orange at most, the user decides (H9), even for a dead or
  stuck axis; the warning names what the input drives.
- **A health report per device** (sketch [health-report.html](gui/health-report.html)), in the
  style of the doctor's second layer. **Two layers, for a casual user** (too much data overwhelms):
  - every card always shows **the health icon** (faint when fine, the finding's color otherwise); the card's bottom
    band (problem and fix) shows the device's worst finding in one line, no new line (cards keep one height);
  - a click on the band opens **the warning alone**, with "Watch it live", "Check again" and "Report";
  - **the report** ("Report", the card's cog menu or a double-click on its health icon, issue or not) keeps the
    warning on top while the device has one (orange / red), then **now**: the calibration (when, rest band, ends;
    the range seen today against it), dropouts and the report rate (D14, D15), a second calibration set (H5); then
    **the history**, session by session, so a device wearing out shows (the data stays on the user's PC,
    nothing is sent, so it isn't tracking). Issues are recorded (no issue entry = all fine), one entry per issue per
    session with its count, kept for good; quiet sessions fold into one line (H8). **And how it wears**:
    per session, a few numbers per axis (its noise at
    rest, where its rest point sits, the range reached), so a sensor slowly getting worse shows **before** it's an
    issue ("Rudder X: twice as noisy as a month ago"). Measured by the doctor off the hot path, like the rest. How
    it's shown and when it becomes a finding: designed with the doctor's window.
  **Same rule as the doctor's window: it doesn't open while On** (no intrusion; a user who feels something's
  off alt-tabs anyway, sees the warning and decides whether to switch off and look).
- **Budget**: applying a calibration is a few operations per axis update, too small to measure; the watching runs
  off the hot path, apart from the button counters. The benchmark profiles get the calibration step.
- Back end first; the guided setup's UI is figured out along the way. **It comes with the doctor's full check**
  (step 4, "The doctor" point 9); the watching (drift, flicker, wear, the report) comes later.
- **Its capture also measures the unit's baseline** ("The missing helpers' planning pass", the
  checkup's split with the calibration): the device read every millisecond meanwhile for its report rate, whether it
  signals (D14) and its noise at rest, kept as the unit's baseline when the calibration is saved; its first slide says so.

- **The probe and the saved capture**.
  Two uses of one piece, **raw readings written to a file**:
  - **The probe**: a small command-line exe of its own in the repo (`probe`), **sent to a tester without a new
    tester build**, reusing `crates/input` so it reads a device exactly as SideStick does. It lists the devices, the
    tester picks one and an axis, then **the console walks through the steps**, one at a time, Enter to go on: hands
    off 5 s (the noise); turn slowly one way, 3 full turns; slowly the other way, 3 turns; a few fast spins; unplug,
    replug, Enter (absolute or a counter: the same value back?). Each step's readings, with their time, go to one
    text file next to it, with the axis's HID usage and logical min / max, for the tester to send. English only, like
    the CLI. Its first job: the trim wheel's range, its counts per turn, whether it wraps cleanly and how fast spins
    look (a jump of more than half a turn can't be told from a wrap).
    **As built** (tested on the VMAX throttle): `sidestick-probe.exe`, a crate of
    its own (`crates/probe`, on `sidestick-input` only); the readings are the device's raw HID input reports, as
    `record` takes them (a counter's wrap shows only in raw counts), **every axis recorded** rather than one picked;
    the file `probe-<VID>-<PID>-MI<nn>-<date>.txt` holds no serial, path or user name; one clock across the replug.
    **HidHide hides the devices from a new exe**: it counts them and says whether it's on HidHide's list (an
    add there is easily left unsaved). COMMANDS.md "The probe".
  - **The capture saved**: the calibration writes its four moves' raw readings, per axis, to a file under
    `%APPDATA%\SideStick` (where exactly). So a guess gone wrong can be replayed in a test
    (`analyze`) instead of reasoned about from the code. The probe's file format, if it fits both. **Already there**: every calibration writes `captures\capture-<date>.csv` under `%APPDATA%\SideStick` (the device, then each reading: time, move, axis, value), replayed by `cargo run -p sidestick-core --example analyze_capture -- <file>`. **Kept per device: the first and the last two full** finished captures (3 full ones in all, 5 at most with the partial ones below; the backup and restore list them): the first is the only record of the device new once a recalibration replaces its baseline (the "starts to wear out" promise), the last two so a bad recalibration doesn't overwrite the last good one. **A partial one** ("Capture again" for the axes ticked: every axis in its rows, only those moved, named by a `# only the axes` line) never pushes out a full one: **the last two partial ones newer than the newest full one** are kept besides, and a full one finished deletes every older partial one. Pruned when a capture reaches its results (`sidestick_core::capture_keep`, on a thread of its own), which ends its file with a `# results` line (a file from before that line: finished once it reached the fourth move): one left halfway, even in its fourth move, goes then too and never counts as one of the last two; a file whose device can't be read, another device's (twins apart: the file names our ID) and a restored pile until that device's next capture stay. The probe's file is the raw HID reports (`record`'s), a format of its own: a counter's wrap shows only in raw counts.

### Live health, its first case: spikes, and the device's file

Sketch: [docs/gui/device-file.html](gui/device-file.html) (validated).

From a capture of a WarBRD (a VPC Flnkr grip, new, its Hall-effect
firmware likely still settling; its latched button 25 was the same story, H6): `ry` sends **one reading far off**
(-0.36, -0.73, +1.000) then straight back, every 5 to 20 s (7 in 60 s). The game gets them when `ry` is bound. **Live
health starts here, at its smallest**: its loop is **watch for
free, detect, propose, treat on a yes**, the spike its first and only case; drift, flicker, wear and the health
report stay later. 
1. **A spike** (EDGE_CASES H17): a jump of **30 % of the travel or more in one reading**, the next reading back
   **within 10 %** of where it started. A jump that stays (a real move, a switch mapped as an axis) never counts. No
   hand does that: a hard flick takes ~50 ms end to end, a few % per reading. The threshold is fixed to start and
   tuned with the data. **The raw reading confirmed it** (docs/FIRMWARE_RESET.md):
   the glitch is one report at exactly an end, back at center the next, one axis only. **Its shape stays general**:
   no "at an end" condition (another brand's glitch may differ); the session log notes
   whether it reached an end, to learn from. **A flick is not a spike**: a hard mini-stick
   flick can pass the test on one axis, but it moves the device's other axes too; so **a jump counts only when the
   device's other axes stayed still in that report**. A glitch on two axes at once would be missed (never seen).
   **"Still", as built** (from raw recordings): no other axis moved more than
   **2.5 % of the travel** in that report. Under the WarBRD's spikes the other axes moved 0.6 % at most (a bump
   included); a main stick in hard use, 1.6 % between two reports at most, so a spike during a manoeuvre still counts;
   a flick swings the mini-stick's other axis up to 11 %. (In raw HID no flick reaches 30 % in one report: 11.5 % at
   most. Only readings DirectInput merges could.) Code: `crates/core/src/health.rs`, the constants beside it.
2. **Watching costs nothing**: each of a device's own reports against the one before, no delay, on every axis of a
   calibrated device (none without a baseline, point 5), in every On session. The
   session log counts the spikes per axis (caught, and filtered once treated). The calibration counts them too
   (point 11), so a spiky axis is proposed at setup.
3. **The doctor proposes** at **3 spikes on one axis in a session** (the dropouts' bar): "{device}: {axis} sent {n}
   spikes this session", the device's stethoscope turning yellow, the issue in its file (point 5). Never applied by
   itself (H3). **While On**: an **orange notice**, its toast in game too ("if
   it's too noisy we'll adjust"), and the window's **silent opening** (it opens behind the game: the user sees it
   on leaving the game; the spikes likely weren't felt while playing). Only On sessions are watched: while
   Off, the engine reads no device.
4. **The treatment, on a yes: "Filter spikes"**, per axis, kept per unit (the unit's fault, not the model's; in
   `health.toml` with the issue's switch, point 8, not in `bindings.toml`'s `[[unit]]`: one place for the
   switch), set from the issue's switch (point 5), **while Off only** (as the
   calibration, H13; grayed while On). A big jump is held **until the device's own next report** (not the engine's
   next wake: the engine wakes for any device): back, it's dropped; confirmed, it passes; no report
   within **two of the device's ticks and 1 ms** (the margin),
   it passes then. **The tick** (H18): the shortest
   gap between two of its reports, measured at its calibration (2 ms on a Virpil): a device reporting on change has no
   fixed interval (a still Virpil sends a heartbeat every ~0.5 s), its tick is fixed. **As built**: the tick is **one over the report rate the calibration already measures** (its busiest window while
   moving, rounded to a common rate: while moving every report changes something, so that rate is one report per
   tick; 500 Hz → 2 ms). A device whose calibration has no rate (calibrated before the rate was measured): **8 ms**,
   the slowest common rate's, so a held jump waits 17 ms at most. Every other reading passes at once. **Off too** (H20; a user who set a fix shouldn't still see spikes in the views): while Off the finder runs the same
   watch on a treated axis, ahead of the touch test and the live views, at its own pace (one read late at most:
   8 ms on the device view, 20 ms otherwise), never in a setup's capture (the calibration reads raw); reset on a
   pause and a reopen. **Filter only**: Off spikes aren't counted (point 3 stays On only: the finder's reads catch
   only some spikes, so Off counts wouldn't compare with On's). **As built**:
   each of the finder's reads counts as a report (the return is read the next time, before the hold's
   deadline), only the treated axes watched, rebuilt after a pause, a reload of the bindings and a switch moved; the axes
   chosen as the engine's (`health::spike_plan`). "Still" compares across a read (8 or 20 ms), not a report: a spike
   while the other axes move fast can get through (the replay, EDGE_CASES H20); not seen in testing, hard swings included (2026-11-28). It applies first,
   before the stacks (and before the calibration's noise filter), so zones and conditions reading the axis see clean
   values too. **Budget**: a confirmed big jump is late by up to two of its device's ticks and 1 ms (5 ms on a
   Virpil), **3 ms at 1 kHz, 17 ms at 125 Hz**: "acceptable for now, we'll adjust if it's too painful", a bandage, said so.
   **The hot path itself is never slowed for watching**: the watch is one compare per report.
5. **The device's file**: **a stethoscope on every device card**, bottom right, its color the device's
   health; a click opens the device's file. Separate from the card's warnings, which are about the setup and the
   profile ("do this now"): the file is the device itself. **Always there**: **gray** = no baseline yet
   (not calibrated: live health has nothing to compare with, and the file says so; **not watched at all**, spikes
   included); **crossed out**, in the same
   faint gray, = its health ignored by choice ("Ignore its health": a state, not a level, so a mark, not a color:
   "we're better than" two grays); **green** = healthy, the file
   showing its data (its tick, noise at rest, spikes caught); a finding takes its level's color (**yellow** to
   look at; **orange** at most for a serious one, H9: health never blocks). A small icon: the color draws the eye
   when needed. **Each issue has a three-way switch**: **Ignore** · nothing (centered, the
   default) · **its treatment** ("Filter spikes"). **Small, in the issue's title row** (the buttons were "too
   big and clunky"): an eye-off icon, a little track with its knob, a pill; hover for the words ("Ignore this issue",
   "Treat: Filter spikes"); an icon sends the knob there, the knob brings it back to the middle. An issue with no treatment (a flickering button, H6) has only
   Ignore. **Ignored**, its card dims and it's no longer counted; **treated**, its outline goes green. **Either way the
   file counts it resolved**: no open issue left, the stethoscope is green, its hover saying "1 treated, 1 ignored"
   (a running filter never hidden). It comes back to its color **when another problem shows or a treated issue
   still reads through** (spikes the filter can't catch, point 10). The switch can be moved back any
   time.
   **"Ignore its health"** (some devices are notoriously bad, a Logitech X56; named so to stay apart
   from the cog's "Ignore this device", H14): a box at the foot of every file, **off by default**. Ticked, nothing is checked on that device (no watching, no calibration spike
   count): the stethoscope is crossed out, its hover "Ignored: your choice". A treatment already on stays on (a choice the user made, not a finding). Not the cog's "Ignore this device" (H14), which drops the device entirely.
   **Each issue, its own card, four parts**: **the issue** (Ry, 14 spikes this session; words only, no axis
   display: it adds nothing) → **the treatment** (Filter spikes, on) → **the
   supposed cause, if any**, said as a guess (a Hall-effect sensor's firmware, likely the grip's) → **the permanent
   fix** (a firmware update, the maker's support). Causes and fixes come from what we know per finding and brand
   (COMMUNITY.md when it's news).
6. **The card's "…" becomes a cog**: it holds the device's setup, so a cog says it better:
   **Calibration…, Set up LEDs, Ignore this device** ("Not used with {app}" renamed; **Remove from profile
   dropped**, the card's ⊖ on hover does it). Bottom right: **the stethoscope, then the
   cog in the corner** (an add-on has no stethoscope, so its cog keeps the corner; in the stethoscope's place an open book opens its controls catalogue, not built yet). The style guide gets the pair (docs/gui/style.html, the card's corner).
   **As built**: the stethoscope's hover says its line
   ("1 to look at: Ry sends spikes", "Healthy · 1 treated"); **the file is a stack of cards** like the sketch,
   the head, each issue, Now, History, "Ignore its health", **centered between
   20 px margins and as tall as the window allows**, its scroll bar right of the cards, never over them. **Each
   switch keeps its date** in `health.toml` ("Filter spikes, on since 2026-11-26"; `since = { ry = … }`). The
   doctor's notice (point 3), as built: once per axis and On session, an axis with no switch only; **no sound** (an
   orange notice, the user likely didn't feel the spikes); **a click on its toast opens that device's file**. While
   On, the card and its file count the running session too (its line "Now" in the history). An issue whose spikes
   were all in an older kept session says so ("14 in an earlier session, none in its last session").
7. **Changes an earlier rule**: "the stethoscope only in the doctor's window" (the footer keeps its words)
   now reads: the footer keeps its words; **the doctor's window and each device's card** have the stethoscope.
8. **Inside**: where the watch sits in the engine (per raw axis, ahead of smoothing), the session log's
   lines. **The store**: `%APPDATA%\SideStick\health.toml`, one file
   beside `checkup.toml` and keyed as it is (the unit, else the place): each issue's switch, "Ignore its health" and
   the spike counts of the **last 10 On sessions** (the file's history), written at the session's end, whichever: a
   switch-off, a stop by itself or a crash (keep them, as long as the hot path pays nothing; a kill
   or a power cut still loses them, accepted). Performance (the three questions): it runs on every update (the benchmark gets it: a
   compare per axis, plus one reading held when filtering); no thread, no wait, no I/O on the hot path; the budget
   moves only as point 4 says.
9. **The first build's scope** (sketch [device-file-first-build.html](gui/device-file-first-build.html)):
   the file shows the **"Now" rows** (calibration, its tick, noise at rest, connection: what the calibration, the
   checkup and the dropouts already know) and the **history** (point 8); spikes stay the only issue (no flicker, H6).
10. **"A treated issue still reads through"**:
    **a spike got through
   when the filter let a jump pass at its deadline and the axis came straight back** (the watch's own test, point 1).
   Counted while "Filter spikes" is on, they turn the issue and the stethoscope yellow again, the switch staying on
   ("9 dropped, but 3 got through"). One rule, no second shape.
   **The file's report row shows the tick** (H18): "Reports: every 2 ms while moving",
   honest for every device (a change rate is not a device's speed); **the checkup's "rate halved" compares ticks**.
11. **The calibration's hands off: spikes and touches** (from
   17 real captures): (a) **no trim by share**: leaving out 2 % at each end
   halved healthy axes' noise (their outer readings are the sensor's lone steps), so the rest zone suggested from it
   would come out too narrow; (b) **only spike-shaped runs are left out**, by **the same definition as the watch and the
   filter** (point 1: one definition, one place to tune), every other reading counted; (c) **a touch is not a
   spike**: an axis spreading wider than the checkup's touch bar (`TOUCHED`) during hands off isn't measured, and the
   hands-off page asks to do it again, as the checkup does (the one "spiky" capture, 2026-11-20, was a hand: 774 ms at
   97 %). Never a touch saved as a baseline. The numbers come with the WarBRD's raw reading (the spike's shape), to
   be judged on the sticks.
   **As built**: `health::spike_readings`
   beside `is_jump` and `came_back`, on the hands off's readings of every axis together (one poll, one clock, so "the
   other axes stayed still" reads them): a jump, **the same reading again while it's within 20 ms** (`RUN_MOST`: a
   report polled again; longer is held, a hand), then back; those readings left out, every other one counted. The same
   for the calibration (`calibration::rest_without_spikes`, the capture's polls) and the checkup's measure
   (`checkup::rest_noises`, every 0.5 ms). `TOUCHED` (0.1 raw, 5 % of the travel) is core's, one bar for both. A
   touched hands off starts again by itself, its page saying "Movement on {axes}: starting again…", nothing of it
   kept (the finder's measure starts again with it); `analyze` measures no rest from a touched one either (a Stop).
   **From its third try it goes on** (H22): the axes still touched get no rest (their zone from the
   let-gos, no noise, no filter, no slow passes asked), no noise in the baseline, and "touched at rest" on their result.
   **On a real data** (`crates/core/tests/rest_replay.rs`, COMMANDS.md): the 27 captures' healthy axes keep their
   whole spread, nothing left out; the 774 ms hand of 2026-11-20 reads touched; the WarBRD's spikes since its flash
   (`bump-after-warbrd.csv`) all left out at both paces, Ry 2.0 wide raw, 0.011 after. **The shape before the flash**
   (H17's open one: 16 %, a tail over ~65 ms, the capture of 2026-11-27 13:14) isn't a spike by the definition: such
   an axis reads touched, and hands off asks again each time ([H22](EDGE_CASES.md#device-health), open: Stop
   today leaves the whole device not measured).
   **Baselines saved before** were measured with the 2 % trim (about half a healthy axis's spread): a healthy axis
   stays far under the checkup's "noisier" floor (±0.5 %), one near it may turn yellow once, until it's calibrated
   again: on 60 s rest recordings (2026-11-27), only **the WarBRD's Rx** (its mini-stick), ±0.0062 at its
   last checkup, ±0.0126 by the new rule.
12. **A treatment no longer needed** ([H23](EDGE_CASES.md#device-health)): a treated axis
   still counts its spikes (the dropped ones too, point 2), so the file can tell when the fault is gone, **whatever
   fixed it** (a new part, the maker's fix, a firmware or not; no firmware cue).
   **The rule**: the last 10 On sessions kept (point 8) **with that device connected**, no spike on that axis in any,
   and **at least an hour of On time with the device in them together** (a start, tuned with the data: the WarBRD's Ry
   sent 31 in 27 minutes). **Only sessions with the filter on count** (else a
   filter switched on late could be offered for removal after one filtered session); the running session doesn't (the
   switch is Off only). **Short sessions never reaching the hour within ten: accepted**.
   **The store**: each session in
   `health.toml` also keeps the device's **connected time** (summed across dropouts, taken at open and close, never per
   report; entries from before read 0: they count toward the ten, not the hour) and **its filtered axes** (only sessions
   listing the axis count: a treated axis left uncalibrated, not watched, never reads clean); sessions drop
   `deny_unknown_fields`, so a field added later doesn't make an older build set the file aside. **The card's line**:
   the style guide's hint color, a plain line under the treatment. **The offer is quiet**: a line on the issue's card ("No spikes in your last 10 sessions: the
   filter may not be needed anymore"), no notice, no toast, no sound; the user moves the switch back, or not. Undoing
   is cheap: spikes coming back are proposed again by point 3. **A new unit** (its own serial) already starts clean:
   the treatment is the unit's, set aside with it and back if it returns (H4). **A part swapped behind the same
   serial** (a new grip on a WarBRD base: the USB device is the base's controller) is invisible to us: this rule is
   what catches it.

## Diagnostics bundle

One action (`sidestick report`, later a GUI button) exports logs, the configuration and device info into a zip,
for debugging and bug reports:
- **Contents**: app version, Windows version, CPU, vJoy and HidHide versions and status; every device with its
  fingerprint and layout, the vJoy devices, what HidHide hides (D5); the bindings and profiles (device IDs are
  random, fine to share); the built-in checks (DirectInput timing, each device's report rate and whether it
  signals its data, D14; a vJoy write and read-back with the tester's OK); the session logs of `run`.
- **Privacy** (good citizen rule; the repo and the app may become public): no user name, no personal paths,
  serial numbers, USB paths and game names kept as they are,
  no window titles or trace logs unless the tester adds them; the device health history (H8) only when the tester adds it or sends us a report through the reporting tool; from the
  learning file, only the games the tester picked, never the other programs. The report shows what it
  contains and where it is. **During normal use, the app sends nothing** (no network, no telemetry): see
  "Testers and reporting" below for what sending a report may do.

### Crash file and session logs, as built

- **Crash file**: a panic hook writes `%APPDATA%\SideStick\crashes\crash-<date>_<time>-NN.txt`: version, time,
  system, the command's name only (its arguments may hold paths), thread, error and where, the last 50 lines
  printed, the call stack with file names only. The last 10 are kept. The next `run` says once "Last session
  ended badly", or "a part of the app crashed and was restarted" when it was (see Reliability).
- **Session logs**: every `run` writes `%APPDATA%\SideStick\logs\run-<date>_<time>-NN.log`, line by line (a crash
  keeps everything up to it): every line `run` prints, the status and performance numbers once a minute, how
  it ended. The last 10 are kept.
- **The crashes' log** (the GPU crash's first files and sessions were lost to the rotation):
  `%APPDATA%\SideStick\logs\crashes.log`, every crash appended (time, version, command, thread, error, where, its
  crash file, the session log's last 30 lines before it; a test crash marked `· TEST`), **never rotated**, emptied only
  by `sidestick crashes --clear`. **Capped at 2 MB** (a crash
  loop could fill it forever; about 600 crashes): past the cap nothing more is appended, so the first crashes stay; the
  entry that reaches it is followed by one line, "crashes.log is full…" (never a `== ` heading), and `sidestick
  crashes` says "full". The crash files go on as usual. A panic message on several lines is indented under `error:`.
- File names always carry a counter (`-01`, `-02`) so files of the same second sort in order.
- Both hide the user's folders as `%APPDATA%`, `%USERPROFILE%`… and the user name as `%USERNAME%`, as a whole
  word only ("Ann" leaves "Announce" alone).

## Files, storage and import / export

- Everything is stored in **one folder**, `%APPDATA%\SideStick`. A folder the user can move: maybe-later
  ([IDEAS.md](IDEAS.md)).
- **On-disk format: TOML** (readable, supports comments, less error-prone than YAML's indentation, unlike JSON
  it can be edited by hand comfortably).
- **Profiles belong to the app**: the user sets everything up in the app, never by hand.
  The app writes the files its own way (defaults left out, its own order), with no promise to keep comments
  or the layout of a hand-edited file. Hand editing stays possible for us and advanced users (`check` reports
  every problem), but it isn't a user feature.
- Files: profiles (mappings, modes), per-machine device bindings, preset library, app settings
  (profile format: [examples/profile.toml](examples/profile.toml); the others to be proposed).
  A profile has one `[[stack]]` per input (`from`), each with `[[stack.action]]` entries (`to`, plus the axis
  settings). Default settings are left out when the app writes a file.
- **Every file has a format version.** On load, older versions are migrated automatically (the
  original goes to the usual `.bak` at the next save, one a session, the last 10 kept: no copy of its own), so code changes never break existing profiles. No exception: any change
  to what a stored value means bumps the version, with its migration. **From the first tester build**: until then the format stays 1 and old files are converted by hand, as
  happened for device space, names becoming IDs and conditions with `in`. Format 2 (profiles, presets, app signals, parked stacks): ["Default times"](#default-times). Device space changed what places on
  an axis mean under `format = 1` with no migration: only test files existed then, so no file in the old meaning is left.
- **Device references are abstract**: profiles only use internal device IDs; the per-machine bindings file
  maps them to physical devices by fingerprint. PID changes, firmware updates, new devices are handled by
  rebinding (see "Device identity"), never by editing profiles.
- **Export / import**:
  - **A profile's export is one text file**, not a zip (a zip gets caught by mail filters, as the report's; it
    passes mail and Discord and reads): `<name>.sidestick.toml`, holding the profile, **its parked stacks** (devices
    removed from it: "Export a copy, then delete" loses nothing), the presets it uses, the
    fingerprints of the devices it needs (every device the profile or its presets name, LEDs included) **without
    their serial or USB path** (the unit's and the PC's), and **a copy of the LED groups it uses**.
    The groups travel as the profile's own copy (the copy switch,
    "The LED canvas" point 3), so a linked LED preset finds them through the copy's `origin`. **Never** the
    calibration, the baselines or the numbered backups (the units' and the PC's: a friend never gets your
    stick's wear), nor **the user's own pictures** (["The Screen action"](#the-screen-action), point 11).
  - **Where**: **the profile row's button, today's "Archive", becomes "Export…"**;
    the delete's "Archive a copy, then delete" becomes "Export a copy, then delete", its numbered backups
    staying next to it (as a delete without an archive today). "Export…" asks where (Windows' Save dialog, in
    Documents\SideStick backups at first); the delete's copy goes there without asking, as the archive did.
    **"+ New" and "Import…", two buttons side by side**;
    the tip points at "+ New" only.
  - **Import**: a name already taken becomes "Name (2)"; a preset of the same ID and content is reused, of the same
    ID and other content kept beside ours, renamed; ours never overwritten (presets compared once their device IDs
    are this PC's). **Devices**:
    1. a device ID this PC already binds stays (your own export, imported back);
    2. else **the loose match**: this PC's devices of the same vendor and the same controls (axes, buttons, hats),
       name and product ID ignored, each taken by one device of the profile at most; a tie is broken by the same
       name, then the same product ID;
    3. **still a tie** (two sticks of the same layout, a LEFT and a RIGHT going to someone else's two):
       **asked at import**: the Tell them apart window's
       look, the profile's devices as the labels, this PC's candidates as the cards, the one the user moves glows;
       "None of them" leaves it missing. Never a silent guess. As built ("Which one is which?", the test of
       2026-12-03 passed): one card per candidate, its axes and buttons live, under it a dropdown "It's…" with the
       profile's devices it fits and "None of them"; a device picked on a second card leaves the first; Cancel
       imports nothing;
       **The other way round is a tie too**:
       two or more of the profile's devices fitting fewer devices here (your LEFT and RIGHT, one stick
       of that layout on this PC) are asked the same way, never given to the first in the file. As built: a
       device is held back when another of the profile's has that same single candidate; one with others left still
       gets one once the exact name took its own;
    4. **none**: missing. It gets a binding of its own (the exported fingerprint, no serial, no USB path) so its card
       shows "missing" with its name and controls, the rest of the profile works; a device plugged in later that looks
       like it is asked about as any "maybe" (Device identity). Binding across models stays a topic of its own (the
       rebind task).
    The CLI's `import` never asks: a tie is missing there.
    **Game links**: a game another profile here is already linked to is left out of the imported one (one game, one
    profile: "it's the user's choice to link said game to a profile"); the import says which.
    **While Off only**, in the app and the CLI (refused while the app runs).
    **The file is untrusted** (mail, Discord): no path in it is ever used (file names are ours), a size cap, a file of
    a newer format refused, the profile checked by the real parser before anything is written. **An import that
    fails leaves nothing**: every file's name, the bindings and the game
    links worked out first, then written, the profile last; a write that fails removes the files written before and
    puts the bindings back as they were.
    **File names Windows takes** (now reachable from someone else's file): a name
    stays the user's, only its file changes: cut to 64 letters, and a Windows device's name (Con, Prn, Aux, Nul, Com0
    to Com9, Lpt0 to Lpt9, any case, before the first dot) gets "-profile" or "-preset" after it (`con-profile.toml`);
    an export's suggested name the same. Files made before keep their names.
  - **The global export / import, in the big overlay's Settings, "Your setup"** (the app-wide things; the doctor's
    footer until 2026-12-14): for the user's own setup (a new
    PC, a reinstall), so **a zip**: every profile and its backups, the presets, the settings, the user's own pictures, the bindings with
    their calibration and baselines (the user's units travel with the user), the session logs left out. **Its
    import is a restore**: it **replaces everything** (the folder's files not in the zip go too,
    unlike the CLI's `restore` of before), Off only, and **first zips the current state by itself** into
    Documents\SideStick backups (nothing lost); the zip is read whole and checked before anything moves (a
    profile's zip or a zip with nothing of ours refused; **a sequential read, stopped as soon as some data aren't
    SideStick's**; **"SideStick's" is a list of our names**: the setup's top files, the profiles, their parked stacks and presets,
    the captures, recordings and crash reports, each with its `.bak` copies (`sidestick_core::restore_check::ours`);
    **a name not ours is left out, not refused**: not restored, named in the restore's note ("Left out, not
    SideStick's: …", said short: a line per top-level entry, a folder with its count, 8 at most); the logs and the markers of what runs now (`engine-on.txt`…) left out without a word. Our files:
    its directory first, every name inside the app folder and ours there once, 1 GB in all and 256 MB a file at
    most, then each file in turn, capped whatever the zip says, text (a PNG for a picture), and not from a newer format (a readable
    `format` newer than ours in a profile, a parked file, a preset, the bindings or the settings): any of those stops
    the restore. The backup zips only our names, text or a PNG and under the cap, so a zip of ours always goes back; a folder with
    nothing of ours (a new PC, only markers or strays) has nothing to zip first, not an error; a test
    reads the app's source for every file it writes in its folder, so a new kind is never forgotten in the list. The
    CLI's `restore` reads and checks the same way), the old folder moved aside, not deleted; then **the app
    restarts itself** on the restored setup (what writes while Off, the device scan, the light
    checks, health, can't save old memory over the restored files). Merging two setups: not a question.
  - **As built**: the engine in `sidestick_core::export` (the file
    written and read, the import planned: kept, found, a tie, missing; then applied: IDs remapped in one pass,
    presets reused or kept beside, the parked stacks remapped), the app's side in `crates/app/src/transfer.rs`
    (Windows' Open and Save dialogs on a thread of their own, the restore). The file is `format`, `kind`, then the
    profile, its parked stacks and the devices (a bindings file, serials and paths stripped on write and again on
    read) as text blocks, then one `[[preset]]` per preset. A name typed without `.sidestick.toml` gets it. **The
    restore** unpacks the zip beside the folder first, moves the setup aside ("SideStick before restore <date>",
    the logs staying), moves the new one in, and puts the old back if a step fails; a helper (`restore-after`, hidden)
    waits for the window to close, does it, then starts the app again. The zip of the current setup is skipped when
    the folder is empty. The big overlay's Settings, "Your setup": "Back up everything" and "Restore…". `SIDESTICK_BACKUPS` moves the backups
    folder (tests on a copy).
  - **Performance** (the three questions): nothing on the update path (the export reads files, the import writes
    them, both from the GUI while Off); no thread on the hot path (the dialogs' thread is the GUI's, gone when they
    close); the budget unchanged.
- **Performance**: the readable format is not on the hot path. Files are parsed once into in-memory structures,
  all profiles are preloaded, and a profile switch is an in-memory swap (no file read, no parsing).

## Notifications

Added 2026-11-01. Principle: **never
intrusive. Only red flags reach the game; everything goes to the app's full notification list.**

- **Two places**:
  - **In game**: only **red flags**, events that change what the user's controls do *right now*: a device lost /
    back, the profile switched, the engine Off, a vJoy failure.
  - **In the app**: the **full notification list**, every event (silent reconnect on another USB port, an
    automatic rebind that worked, startup info, …), plus the log.
- **Severity routing**: each notification type has a level (GUI "Levels") and a default route. Quiet by default.
  The user turns sounds off (all or per kind: "as built" below); changing a type's route: later.
- **Three in-game channels**, chosen per severity (a red flag uses overlay + sound by default, LEDs if set up):
  - **Overlay**: short toasts in a corner, fading out; repeats merged ("×3"). A separate, always-on-top,
    transparent, **click-through** window that never takes focus (can't steal input or trigger profile
    switching). Shown on the **monitor the game is on**. Works over **borderless / windowed** games only.
  - **Sound**: a short cue or a voice line ("left stick disconnected"). **Works everywhere**: exclusive
    fullscreen, **VR**, any monitor.
  - **LEDs**: e.g. flash a device's LEDs red when another device drops (reuses LED control).
- **Exclusive fullscreen**: no overlay without injecting code into the game (the Discord / Steam technique),
  forbidden by the good citizen rule. Sound and LEDs still work (EDGE_CASES N2).
- **VR**: a desktop overlay is invisible in the headset; sound (and LEDs) carry the red flags.
- **When**: the overlay is still to come (egui / eframe can open transparent, always-on-top, click-through
  windows). Until then, the GUI's notifications, the CLI's console messages and the log do the job.
- **The overlay's shape** (design only, built after the game telemetry):
  - **Its own process**, a small exe of its own (not the notifier, which stays the simplest piece: sounds and the
    crash alert): if it dies, only the overlay is gone. It reads what it shows from `run` over a pipe, as the notifier
    and the telemetry add-on do; its drawing never waits on the engine.
  - **An add-on, in its own zip**, for that crash protection and so that only those who want it have it.
    Without it, red flags keep the sound and the LEDs. **Never as administrator**, as every add-on (IDEAS.md "Step 1, PR 3"): it only
    shows a window, which shouldn't need it even over a game running as administrator; to test then, with the anti-cheat.
    How it's added and shown (it is no game, so no device card by itself): its planning pass.
  - **Placed by the user, per game** (every game's HUD differs): in the app, a picture of the game's monitor where
    the toast box is dragged, and **"Show a test toast"** to check it in game. Nothing over the game ever takes input.
  - **Shown only while something shows**: a window over a borderless game makes Windows' compositor blend it, which
    can take the game out of its fastest presentation path (a little frame latency, G-Sync / FreeSync upset on some
    setups). That cost is the window's, whatever thread or process draws it; hidden, it's gone.
  - **A permanent mode display** (Feedback) is **the user's choice**: an option, off by default, its pros and cons
    said where it's switched on ("always visible; may add a little latency to the game and upset G-Sync on some
    setups").
  - **Light to draw**: toasts don't need the GUI's GPU stack; a small window drawn on the CPU will do (to weigh at
    the build).
  - Beyond red flags, candidates to show: the active game state config, a game telemetry notice, a loop cut by the
    breaker (each a notice with its level, as any).
- **To test then**: that Star Citizen's anti-cheat (EAC) tolerates the overlay window (it's not injection, so
  it should).
- Replaces the earlier rebind-only setting (`always / not_in_game / once / never`).
- Related: the mode overlay (Feedback) can share the same overlay window.

### Notifications, as built

Windows' own sounds for now; a dropout is said at
once; a profile linked to no game counts as in game; one app-wide `settings.toml`.
- **Typed notices** (`sidestick_core::notice`): every message `run` gives about devices, profiles, modes, macros,
  focus and crashes is a `Notice` (an enum with its values), with a kind, a severity and a default cue. The CLI
  words them in English (`notify.rs`); the GUI reads the same notices (worded from its translation files); the
  overlay will.
- **Each kind's level** (the six of GUI "Levels"; the full list in `NoticeKind::level`, 2026-11-16, replacing the
  red flag / warning / info list of 2026-11-03): **red** when controls do nothing: a device gone, stuck in a mode,
  a helper thread crashed, **`run` stopping by itself** (vJoy failing, a helper crashing twice), **the app
  crashing**, **a needed device missing** (3 s after the start, and again each time the game comes to the front:
  the start is usually before the game), **a device that can't be read** (to confirm, hidden by HidHide), **keys
  blocked by an admin game**, conditions that broke. **Orange**: a device dropping (a short dropout may end by
  itself), an optional device gone, bindings not saved, the polling fallback, LEDs unreachable, the window
  crashing, a device's layout or USB ID changed. **Yellow**: a repeating macro (Q6), zones dropped. **Gray**: that macro **stopping** (it only calms down: no
  toast). **Blue**: a
  profile switched, devices ready (no toast at each start), a game in front, a device reopened under
  the same handle (its own notice, the layout changed, is the orange one). **Green**: a device back, a profile exported or imported, the setup backed up or restored. A sound is the
  kind's own, whatever its level (a profile switched still plays).
- **The notifier** (notifications must outlive a crash). No thread outlives its
  process, and a hard crash (a fault in a DLL, a stack overflow, killed) runs no code at all, so `run` starts
  this exe again as `sidestick notifier` (hidden; no window, and its own process group: Ctrl+C in `run`'s
  console doesn't reach it). `run` sends it lines on a pipe (`cue alert`, `in_game 1`, `bye`) from its sound
  worker thread. **The pipe closing without `bye` means `run` died**: the notifier plays the alert (if the
  game was in front, and `sounds.app_crashed` isn't off), then ends. During a panic, `run` doesn't say `bye`.
  If the notifier can't start or dies, `run` plays the sounds itself. The overlay gets **a process of its own**, not
  this one (2026-12-13, "The overlay's shape" above).
- **Game detection stays in `run`**: it feeds the engine (switching,
  keys, macros, "in game"), has no reason to outlive it, and is already its own crate; and the notifier must
  stay the simplest piece, the least likely to crash. The overlay's "which monitor is the game on" (N7) comes
  from `run` or from the `game-detect` crate called in the notifier.
- **A dropout**: its sound plays at once (Windows' "Device Disconnect"); then the device either comes
  back (online, "Device Connect": the good news) or is counted gone after 9 s ("Critical Stop"). A device online
  for the first time, at start, plays nothing.
- **Sound only in game** (N1, P4): the active profile's game in front, or the profile linked to none.
  Out of game the console line is enough. So `run` now watches the focus whenever a profile is linked.
- **Bursts** (N4): the same cue doesn't play again within 3 s (a flapping device: one "lost", one "back"); the
  same notice within 5 s rewrites its console line with `(×N)`; the session log keeps every one.
- **Settings**: `%APPDATA%\SideStick\settings.toml`, optional, `format = 1`, `[notifications]`: `sound` (all
  off), `sounds.<kind> = false` (one kind off). Unknown names are an error, at start (`sidestick sounds` checks
  it). Example: `docs/examples/settings.toml` (a test reads it).
- **Performance**: notices come on events (a few a minute), nothing per update. The main loop only hands a cue
  to the sound worker (no wait); the worker writes one line to the notifier's pipe. The notifier is an idle
  process waiting on its pipe. Each sound played is a line in the session log.
- **Later**: the overlay, LEDs as a channel (LED control), voice lines (translated) and **sounds of our own**.
  The list in the app
  and the notices worded from translation files are built (GUI).
- **Tested on the PC** (a profile linked to Sublime Text): in front, a pulled cable played
  "lost" then "back", 9 s away "Critical Stop"; a VPC save or a cable pulled with another window in front
  stayed silent (saving in the VPC app brings it to the front: not in game). The notifier, heard on a real PC:
  `run --panic-after 6` and a hard kill of `run` (`taskkill /F`) each played "Critical Stop", then the notifier
  ended; Ctrl+C left nothing behind. A rudder unplugged before the start: `RED FLAG: … isn't online` after 3 s with
  "Critical Stop", then "Device Connect" when plugged in.


## Feedback

Every feedback channel is optional and can be on at any time: the user decides, each one is a separate setting.
- On-screen overlay showing the current mode (great for debugging, can be intrusive, so the user chooses).
- Sound / voice cue on mode change.
- Device LEDs (e.g. Virpil) reflecting the mode: see [LED control](#led-control).

## LED control

**Not a priority in the timeline, but designed now** so it fits in later without a big refactor. Uses: mode
display, switch states, warnings. What must exist from the start: LED as an output kind in the data model,
modes able to carry LED states, and an LED backend trait next to the input / output ones.

- **An LED is an output**, like a vJoy button, so it lives in action stacks and reuses the button behaviors:
  set color on press / on release, toggle ("retain until pressed again"), blink.
- **Modes can set LEDs**: each mode can define LED colors, layered like the modes (missile mode turns the panel
  red; leaving it restores combat's colors).
  **Decided (step 3): the live buttons' LEDs first, then the modes' paint.**
  - A mode lists LED colors (`leds = [...]` in its `[[mode]]`, solid or blinking); the default mode's go in
    `[profile]` (a profile's own scheme over the device baseline). A mode inherits its parent's list like its
    stacks; an overlay brings only its own.
  - **A button live in the current mode owns its LED** (its own stack or an inherited one): its color while
    held, its `off` color when released. Missile painting the panel purple doesn't paint over the gear LED while
    the gear button's stack is live there: the press still works, so its light does too.
  - **The modes' paint covers the LEDs no live button claims** (a button without `off` claims its LED only
    while held): top overlay first, then the base mode, its parents, the profile, then the device baseline.
  - To change a button's LED in a mode, give that mode its own stack for the button (a copy or a fresh one),
    as for any change in a mode: then that stack's LED behavior is what shows there.
- **Priority**: an action's LED > the active mode's LED > the device default. When an action stops, the LED
  falls back to the level below.
  **The device default is our own baseline**: Virpil can only put *all* its LEDs back to
  its own colors at once, and can't tell us what they are, so the bottom level is ours, known LED by LED:
  - each device has a **baseline**: the color of each of its LEDs while `run` runs, stored with the device (its
    binding, with the list of its LEDs), shared by every profile. The user sets a global scheme first and
    refines it later; a profile may override part of it later (one more layer);
  - an action's `off` color (on release) **defaults to the baseline**; set in the action, it overrides it;
  - an LED with **no baseline entry is left as it is** (as Virpil set it) until an action drives it: a new user's
    LEDs don't all change on the first `run`, and a user who drives a few LEDs needn't list the others. We don't
    know how many LEDs a device has (Virpil doesn't say), so there are always LEDs we've never heard of;
  - an LED an action drives with **neither a baseline entry nor an `off` color** goes off on release, and
    `check` and `run` warn (G6);
  - on stop and after a crash, **Virpil's own colors come back** (G1): our baseline lives only while the app
    runs, it is never written into the device (that is its configuration). We only act where we have explicit
    control.
- **Never slows down input**: LEDs run on their own worker; only the latest state per LED is sent, and a slow
  device or tool can't block anything. (JG runs Virpil's external LED tool for each change, which can freeze
  input.)
- **A backend per brand**. Virpil first: either through Virpil's LED tool (known to work) or by talking to the
  device directly (faster; protocol to check on the PC). Virpil specifics seen in JG: LEDs have numeric IDs
  (e.g. panel button B1 = LED 16), 4 brightness levels per color channel.
  **Decided: direct HID**, no Virpil tool. One HID feature report per change, sent from
  our LED thread to the device's vendor-defined interface (`MI_01`, usage page `0xFF00`; all 4 devices tested
  have it), through Windows' own `HidD_SetFeature` (no new crate). Protocol from the community
  (charliefoxtwo's Virpil Communicator, as in JG Ex `gremlin/virpil_led_hid.py`): report ID `0x02`, 38 bytes,
  byte 1 the board (`0x64` default, `0x65` add-on, `0x66` on-board, `0x67` slave, `0x68` extra), byte 2 the
  command (the LED's number on that board), the color byte at the LED's place (`0b10bbggrr`, 2 bits per
  channel), `0xF0` last. Safety: only that one report, only on the vendor interface (never "try every
  interface", as JG Ex does: the same interface carries the device's configuration), and the first write is
  checked against Virpil's tool.
  Error handling: G1, G2, G4 in EDGE_CASES (agreed).
  **Seen on the PC** (4 Virpils, firmware 2026): the vendor interface has feature
  reports 2 (37 bytes: the LED one), 3 (209), 4 (20) and 255 (131); Windows wants a buffer of the longest, ours
  at its start. The check is "report 2 of 37-38 bytes" (`takes_leds`). Set, blink and reset worked at the first
  try on the throttle. **One report sets every LED of its board** that has a color byte, a zero place
  leaves its LED as it is: so one write per board per change, whatever the number of LEDs. A
  write takes ~3 ms (up to 5) and blocks: never on the input thread. HidHide hides the vendor interface too:
  LEDs need our exe on the whitelist.
- **Brands: a module per brand**:
  each brand's LED protocol is code, built into the app behind the `LedBackend` trait, the
  vendor ID picking it at launch. **Never loaded from files** (Rust has no stable ABI for plugins, and a stranger's
  plugin could crash the engine mid-flight). Why: two brands in, the protocols differ in more than values (Virpil's
  one write per board; the DualSense's checksum over Bluetooth, its one report shared with the rumble and the
  triggers, left as they are), so a file able to say it all would be a little language of its own. The cost, once,
  with the second brand: `LedId` a brand's own address (`Virpil { board, number }`, `DualSense { Lightbar |
  Player(1..=5) }`: the type system keeps one brand's address from reaching another), each LED saying what it can
  show (any color, white, on / off), the canvas and the picker following it; colors stay shared (RGB, each device
  shows what it can). **What it gives up**: a file we send back to a user (`led import`) or one a user makes:
  a new brand comes with a release (the device list shipped with each release anyway).
  - **A brand is more than its LED scheme** (D25): **one entry per maker** holds all we know of it: its vendor ID(s), its name (the
    home cards), its programs and what each means to us, and its LED control scheme (its module, above). Virpil's
    programs: VPC_JOY_SETUP.exe (not a game for game detection; may fight us over the LEDs, G2; a dropout while it's
    in front doesn't count, D25), VPC_LED_Control.exe (the LEDs, G2); VPC_JOY_SETUP.exe also flashes the firmware, no updater of its own. Today that
    knowledge sits in four places (`sidestick_core::bindings::brand` for the name, the doctor's `vendor_tools`, game
    detection's "not a game" list, `sidestick_output::brand` for the LEDs): **a new brand is then one entry, not a hunt
    through the code**. A brand without an LED scheme (VKB today) is an entry too: `has_leds` asks for the scheme,
    not the brand. The `Brand` enum and its plain data (name, programs) sit in
    `sidestick-core` (the doctor, game detection and the cards need them, LEDs or not); `sidestick_output::brand` keeps
    the LED side, matching on the same `Brand`. **As built**: `sidestick_core::brand` (`Brand`: vendor IDs, name, programs; `Role`: `NotAGame`, `SetsLeds`, `RestartsDevice`); output's LED enum renamed `LedBrand` first (so the compiler named every "has LEDs" test: five read `Brand::of(..).is_some()`), matched on core's `Brand`. One visible change: a DualSense's card says "Sony" (its vendor ID had no name).
  - **Winwing next** (from a tester's rig): a brand entry for Winwing, LEDs or not: **SimAppPro**
    (its program, driving the panels' displays and lights) not a game, and the doctor names it when a Winwing device is
    hidden from it ("SimAppPro needs HidHide's whitelist", the guide's HidHide page, "Keep your other programs
    working"). Its exe name to confirm from a tester's PC. **USB vendor ID `4098`** (a tester's `list`, 2026-12-09):
    PAP-3 (autopilot, `BF0F`), PFP-3N captain (FMC, `BB35`), 3N PDC L (`BB61`); each one game controller interface
    declaring 128 or 64 buttons whatever is really fitted, real serials. **Its outputs** (the PAP-3's share): reports
    2 (13 bytes) and 240 (63 bytes), on vendor page `00FF` inside the joystick collection; its inputs carry the same
    two reports back. Which byte does what: not known yet (G24).
  - **Standard LEDs** (HID LampArray, Windows 11's Dynamic Lighting, which describes its own lamps; the HID LED
    page's on / off LEDs): one generic module would cover every brand using them. **Waits for a tester with such a
    device**, like any other brand.
  - **Sony, the second brand**:
    - **One module per brand, not per model** (a brand most likely keeps its protocol for a few generations):
      the DualSense (PS5) and the DualShock 4 (PS4, a lightbar only, on a report of its own). **Only the DualSense is
      tested**: step 3, the DualShock 4, waits for a pad to test with, like
      any brand without a tester. Picked by the vendor ID (0x054C); what makes a device "have LEDs" (`has_leds`, today Virpil's vendor
      ID) becomes the modules'.
    - **Its LEDs**: the lightbar (any color, 8 bits a channel) and, on the DualSense, the five white player LEDs (on /
      off). One output report sets them all, its "valid" flags naming only what we change: **the rumble, the
      triggers and the mic LED are never touched**.
    - **Placed already**: a model whose LEDs never change
      gets them on the canvas at once (the lightbar on top, the five in a row under it), movable and nameable as
      any; **no Find my LEDs** for it.
    - **No new device state**: a device is in a profile, not in one, or "Not used", nothing more. **A device out of the active profile isn't driven**:
      it keeps its LED
      setup (layout, groups, own colors), but neither its own colors nor the profile's LED actions reach it while On; one
      that leaves the profile (an edit, a switch) is handed back to its own colors. A pad kept for its lights only is in
      the profile with nothing mapped (no Pre-map warning since the same test). The canvas's preview still reaches every
      device; **an app signal only the active profile's**.
      **A profile's LED action offers only the profile's devices**:
      its picker hides the others; an action already on one keeps it, its line says
      so in orange ("<device> isn't in the profile", the test: shorter) and its board stays shown to take it off. **A mode's LED layer lists the profile's devices only** too; the device's own colors (its setup, under every profile) keep them all. A signal's editor lists every
      device (a signal is the PC's).
      a DualSense is the test-bed, put in whatever state a test needs: device management at large too.
    - **USB only**; Bluetooth later, if ever (contextual, mostly gamepads, and our users can plug them in).
      Before trusting it: a first write over Bluetooth may switch the pad to a fuller report mode, and Windows'
      joystick reading may lose its inputs until a reconnect (to check then).
    - **Steam and games may paint the lightbar too**: last writer wins, no fight, as with Virpil's own app
      (G2). Seen 2026-11-22: Battle.net or the RSI Launcher repaints it blue every few seconds while running (our color
      shows for a moment only); to pin down which, then a word for the user (the doctor or the canvas).
    - **Handed back to its plugged-in look** (EDGE_CASES G20): a pad keeps no colors of its own, so
      Off, a quit and the crash hand-back (G1) send the lightbar blue and the player LEDs off, never black.
    - Performance: on the LED thread, one write per change (a few bytes, USB), nothing on the input path; the
      budget unchanged.
    - **As built, step 1: the brand layer** (no behaviour change):
      `sidestick_output::brand` picks a brand by vendor ID (`Brand::of`) and is the only door to LEDs: `has_leds`
      (the doctor, the device view, the LED thread), `interfaces` (every HID interface of a known brand, as
      `LedInterface`, vendor ID included), `open` (a `Box<dyn LedBackend + Send>`, what the LED thread and the crash
      hand-back hold). The HID listing is shared (`hid`), each brand's reports live in its own module (`virpil`,
      built and tested on every platform; its Windows writes beside them). One brand's address reaching another's
      module is refused at run time (`LedError::WrongBrand`), not at compile time: the boundary is one `match`, good
      enough. Steps 2 and 3: the DualSense, then the DualShock 4 (waits for a pad, see above).
    - **As built, step 2: the DualSense** (tried on a real pad): `LedId::Sony`
      (`lightbar`, `player:1` to `player:5`), each LED saying what it shows (`LedShows`: any color; on / off for the
      player LEDs, the picker offering only those two). The report: 48 bytes over USB, `WriteFile` on the game interface;
      only the lightbar and player LED flags set, so rumble, triggers and mic LED are left alone. The lightbar's
      first color carries the one-time "light out" in the same report (sent alone before a player LED, it faded the
      lightbar out). **The player LEDs are mirrored by the firmware** (1 with 5, 2 with 4, 3 alone): kept as five LEDs,
      the canvas setting a pair's on / off together, **and a profile's LED actions too** (an action on player 1 lit 5 on the pad while the preview showed 1 alone): the action editor offers on / off only for them and sets the pair. **Placed already**: its layout is filled in when the bindings
      load while it has none (`brand::fixed_layout`), written with the next save. **For a pad, the canvas hides** Find
      my LEDs, "This device has no LEDs", the groups and "Back to Not placed" (they make no sense for a
      pad). Still to check in a game: a rumble uncut while we paint the lightbar.
  - **The Loupedeck Live, the third brand** (built): its 8 round buttons, over the
    serial port its inputs come from ([IDEAS.md](IDEAS.md#step-2-as-built-its-lights)). **Its 12 touch keys too**
    (["The keys as LEDs, to build"](#the-keys-as-leds-to-build)).
- **Unknown devices**: an unknown device's LEDs are **never worked out by sending it
  test reports** (its vendor interface also carries its configuration, sometimes its firmware update). Instead:
  - `doctor` (at first run, and the light check at each start) lists LED-capable interfaces: known ones,
    standard ones (Windows 11 Dynamic Lighting, HID LampArray: they describe their own LEDs, to look at with
    the second brand), and unknown ones, with "we don't know its LEDs yet: share its details";
  - **the app says so too**: a notice (a popup in the GUI) for a connected device that isn't
    in our library, "we can't drive the LEDs of X: it isn't in our library yet", with the question "help us add
    it?" leading to the share below; `doctor` asks the same. Once per device, and "no thanks" is remembered;
  - sharing builds an **anonymous file** (device name, USB IDs, firmware version, the interface's report IDs and
    sizes, **its raw HID report descriptor**, read-only and the most useful for the
    work; nothing personal), shown in full before it goes, carried by the reporting design we already have
    ("Testers and reporting": GitHub issue, email or copy, the user's choice and click). It sorts the device (a
    known brand, standard LEDs, or vendor-defined), never says what a vendor-defined report means: that's our
    research (community tools, public drivers), then a module;
  - **Filled in**:
    - **Who is asked**: a game controller (joystick or gamepad usage, never a keyboard or a mouse) with output or
      feature reports whose **fields** are on a vendor page, without a brand module: **sorted by the fields, not by
      the collection's label** (from a tester's two shares, EDGE_CASES G24): a vendor
      collection of its own or inside the game controller's own collection, both count. A vendor page is `FF00` and up,
      plus `00FF` (Winwing writes its vendor page that way). Never asked for: force feedback (page `0F`), a keyboard's
      LEDs (page `08`). HID LampArray (usage
      page 0x59) is "standard", never asked. We can't know such a device has LEDs (many use that collection for
      their configuration or firmware), so the question says "if": **"{product}: unknown LEDs"**, "{app} doesn't know this maker's LEDs
      yet. If your {product} has some, would you help us add them in a future update?" (the messages review;
      was "From the doctor"), the same words in the notice and the doctor's card.
    - **The carrier**, until the repo is public: as a report ("Testers and reporting", point 5), a new email to the
      project address, the file on the clipboard; and "Copy". No GitHub page yet. Plain text, no zip (it's small).
    - **The look** (sketch [led-share.html](gui/led-share.html) validated): the notice as a toast
      (the notifications' look, bottom left with the app's other toasts: "No thanks", "Help us add it…"), **only while Off** (never while flying,
      as every doctor's note); the doctor's card with the same words and buttons, **"No thanks" always left, "Help us add it…" right**
      (one order everywhere); the dialog "Share the details of [device]", "This
      is all that goes:" over the whole file in a scrolling box, "Copy", "Send by email", "Cancel" (**"Close" once Copy
      or Send put the details on the clipboard**, "Cancel" read as undoing what went).
      **Both buttons put the file on the clipboard first, and the dialog says how each went** (the
      outcome comes back typed from the controller, its words in `en.toml`; each button's apart, so one never
      wipes what the other said): "Copied" beside "Copy", or "Not copied" in orange (another program holds the
      clipboard). **"Send by email" then opens a `mailto:`** (to and subject only; Windows opens the
      default mail app), the dialog saying so ("paste them (Ctrl+V) and send"), or, **when no mail app opened, saying
      that and that the details are on the clipboard for an email to us**; **a failed copy opens no email**, the note
      saying so. **No email opened** (the copy failed, or no mail app): the note's outline orange,
      not blue. **the proposal, agreed on 2026-11-23**: Windows is asked first
      whether an app takes `mailto:`, and with none, no launch (on the PC that day, `mailto:` pointed at a mail app
      since removed and Windows answered with its own "pick an app" box). The file can't ride in the link (a `mailto:`
      body is cut past ~2,000 characters in some mail apps, and the file's line breaks triple in it). A webmail user
      with no mail app: "Copy". Once asked ("No thanks", or the details on the clipboard): the card calms to a note,
      same title, "{app} won't ask again, but you can still change your mind.", with "Help us add it…" still there; right
      after "Send by email" too (we can't know the email went).
    - **"No thanks"** is kept per PC in `settings.toml [doctor]`, by USB vendor and product ID.
    - **As built** (tested): the doctor sorts each listed model by its HID
      interfaces (a brand module: known; a LampArray page: standard; an output or feature
      field on a vendor page, `FF00` and up or `00FF`, wherever it sits: asked; G24: a
      tester's two shares sort "vendor-defined"; the share lists each interface's
      "Sent on" pages), read again only when the models plugged in change. Asked models go in `[doctor]
      led_asked = ["044F:B687"]`, written on "No thanks", or on "Copy" or "Send by email" once the details reached the
      clipboard. **The raw descriptor isn't
      there on Windows** (no user-mode call gives it): the file carries **Windows' own description of each interface**
      (its preparsed data, `IOCTL_HID_GET_COLLECTION_DESCRIPTOR`, ~0.5 to 1.5 KB each, in hex), from which hidapi's
      tools rebuild the descriptor, plus each interface's report IDs and longest reports (sizes per report left out:
      counted from the fields they were guesses, 3 bytes for a real 37). The dialog's buttons follow the dialogs' one
      row: "Copy" left, "Send by email" then Cancel right (replacing the sketch's Cancel first). The question isn't kept in the footer's "seen" level: answering it is
      seeing it. `sidestick doctor --share VID:PID` prints a model's file (COMMANDS.md).
  - if more is needed, **a willing user helps in two more steps**, each asked on its own, never more than they
    agree to (the share alone says what a device has, never what its reports mean):
    1. **Watching the vendor's own app**: the user records the USB traffic (a capture tool and our guide) while
       changing one LED color in the vendor's app, that device only. We send nothing: a module only ever sends
       what the vendor's app itself sent (how the community found Virpil's protocol).
    2. **A hands-on test** (`led identify`: "which LED blinks?"), only once a candidate protocol exists: it checks
       the module and maps the LEDs, never guesses.
    **The first case**: a tester's Winwing and Turtle Beach devices, the guide
    written and tried with them; **the shares are in** (2026-12-09): both have vendor outputs inside the game
    controller's own collection, which the doctor didn't ask about (G24). **Turtle Beach VelocityOne Flight**
    (`10F5:7001`, firmware 10.50): two interfaces of one name (`MI_00` the yoke: 3 axes, 20 buttons, 2 hats; `MI_01`
    the throttle quadrant: 8 axes, 14 buttons: twins to tell apart, "Rename…"), its serial its own name; the yoke's
    output report 3 (63 bytes, page `FF00`, likely its 12 LEDs), the throttle's none. **Winwing PAP-3**: "Winwing
    next" above;
  - the brand's module ships with the next release (no download by the app).
- **LED sequences**: a timed list of LED steps, like a macro for LEDs: e.g. "blink red for 4 s, then solid green".
  Each step: color or pattern (solid, blink) + duration; the last step stays. Works with toggle: one sequence
  on the first press, another on the second. In the GUI: the stack's LED action is itself this list, with a target
  per line ("The LED canvas", point 16, 2026-11-13).
  Reference use case (Star Citizen landing gear, faking a game state we can't read): press gear → blink red
  for X s → green; press again → blink red for X s → off (or another color).
  Pressing again mid-sequence interrupts it and starts the other one (the latest action wins).
- **LED identify tool**: blink an LED ID to find which physical LED it is (like the vJoy identify tool).
- LED inventory per device (IDs, color capability, its baseline) is stored with the device binding.

### LED control, as built

- **Action**: a button action like a key (every button behavior, conditions, zones), its lines
  ("The LED action as lines, as built", below); a look is solid or blinking (`blink_ms`, 100 ms to 10 s, on the first
  half; the second half `blink_off` if set, else what's under). The engine's
  `Outputs::leds` holds, per LED, the state of the last live action holding it, else the `off` color of the last
  action with one, else `None` (fall back). During a brief dropout (D15) a stack's LED actions keep what they
  showed, as its state is kept: the LED thread sees no change, so a sequence doesn't play again on the return.
- **The LED thread** (`run`): `run` hands it the outputs only when they changed, never waits. A pure planner
  (`sidestick-output::led::LedPlanner`) resolves `None` to the baseline, or off for an LED an action drove once
  (G6), and gives only what changed, per device: one report per board. It times the blinks itself. A device it
  can't reach is looked for again when `run` sees it come back, or every 10 s; then it gets all its LEDs (G4).
- **G1**: on stop the thread resets every device it wrote to; after a crash the notifier does
  (`leds <interface path>` lines). Closing the console window is a stop too: the handler waits (4 s at most) for
  the cleanup, since Windows ends the process as soon as it returns. When everything is killed at once, the
  notifier with `run` (seen 2026-11-03: the Claude desktop app's terminal ends a tab's whole job, and its job
  forbids leaving it; Task Manager's "end process tree" does the same), the interfaces noted in
  `leds-in-use.txt` (app folder) get their own colors back at the next `run` start, which says so. The notifier
  still tries to leave `run`'s job where that's allowed. Until then the LEDs stay ours: nothing runs to fix them. **G2**: a warning at the start if `VPC_JOY_SETUP.exe` or `VPC_LED_Control.exe`
  runs. **G6**: a warning per LED with nothing to fall back to (`Profile::led_warnings`).
- **Two devices with the same PID and no serial** (two identical sticks; Virpil also lets you change the
  PID): matching an LED interface to its input device is by PID then, and can't tell them apart.
  Built: when more than one interface matches, `run` takes none and says so (`led list`, the
  `LedsUnreachable` notice with a reason). **To build with `doctor`**: only when it's needed,
  `doctor` at startup (never once a profile runs) blinks one device's LEDs and asks which of the two it is; the
  answer goes into the binding (the LED interface's USB path, next to the input path it already stores). A port
  change re-asks both, as today. Until then, and whenever it's still unsure, `run` drives no LEDs on those devices
  and says to run `doctor`.
  **Paired without asking first**:
  one physical device's LED interface and input interface share a USB parent in Windows'
  device tree (`CM_Get_Parent`), whose instance ID holds the port when there's no serial. So twins are told apart by
  their parents, no question asked. **Checked on a devices first**: on each Virpil and the DualSense, both
  interfaces must find the same parent (no twins needed to prove the mechanism). **The question stays only where that
  fails** (a hub flattening the tree): "press a button on the blinking one" (no names; pointing by pressing, as Ctrl +
  press in the conditions editor). Designed now, **built only when a tester with twins comes** (nobody can test it
  before). **For known LED brands only** (2026-11-25): which twin is which for the profile is the move-it window, any brand ("The missing helpers' planning pass", identical devices).
  **The pairing, as built**: each listed interface of a known brand carries its USB device, the
  first parent in the tree that is neither a HID collection (`HID\…`) nor one interface of a composite device
  (`…&MI_xx`), compared whole, never parsed. A bound device's LED interface: the only one with its USB IDs, else the one
  with its serial, else the one under the same USB device as the interface its input is read from (its DirectInput
  path, found in the same listing). Anything less sure stays "which is which isn't known" (no guess). Checked on a
  real PC (2026-11-28, `usb_tree_probe`): each Virpil's input (`MI_00`) and LED (`MI_01`) interfaces meet at one
  USB device, four distinct ones, all through a USB hub that didn't flatten anything; the Virpils' USB device is named
  by their serial, the DualSense's by its port (no serial: the real twin case); the DualSense reads and lights on one
  interface. `led list` says how each bound device's LEDs were found; the hidden `led pair` runs the parent step alone on every device plugged in (2026-11-28: the same LED interface as before on all five, the DualSense's DirectInput path found in the listing as is). Off the hot path: only in the device map's HID
  listing (a few device-tree reads per interface of a known brand).
- **Performance**: benchmark with LEDs (real-sized 20, crazy user 200): 13.4 µs and 127 µs per update (before:
  13 and 114). LED writes in `run --stats` and the session log.
- **Modes (step 3)**: `Profile::mode_leds` (mode, LED, state; the default mode's from `[profile] leds`). The
  paint, per LED the first mode in the stacks' search order that lists it, is worked out only when the modes
  change (with the effective stacks). After the stacks, each LED no live action claimed (`None`) takes the paint;
  the rest falls to the LED thread (baseline, then off). An action's `off` counts only while its stack is live
  (its mode in charge, conditions true). G6 doesn't warn about an LED the profile's own colors list. Benchmark
  with 10 / 20 LEDs per mode: 13.6 µs and 126 µs per update, unchanged.
- **Sequences (step 4)**: `[[led_sequence]]` with `name` and `steps` (`{ color, blink_ms?, blink_off?, ms }`, the
  last without `ms`), by name like macros. `LedState::Sequence` shares its
  steps (`Arc`); an action shows one with `sequence`, and `off_sequence` for its off state; mode `leds` can too.
  The LED thread times it like a blink, from when the LED's state changed: a press mid-sequence starts the other
  one. **Before its button was ever on, an `off_sequence` shows its last step** (a start doesn't play
  "gear going up"). Benchmark with a quarter of the LED actions on a sequence: unchanged.
- **The full order for one LED**, top wins (engine, then LED thread): a live action holding it → a live action's
  `off` → the top overlay's paint → the base mode's → its parents' → the profile's → the device baseline → off if
  an action ever drove it, else left as the device has it.
- **Watched like a helper**: the LED thread hands its LEDs back after a panic too
  (`catch_unwind` around its work), then `run` restarts it once (`RED FLAG: the LED thread crashed, restarted`; a
  new one sends the baseline and the current state again), a second crash within 60 s stops `run`. Test:
  `run --panic-thread leds` (a restarted helper's test crash comes after 1 s, the real "crashes again at once" case).
- **Two devices it can't tell apart**: an LED interface goes to a
  binding by its serial, else by its USB IDs only when one plugged-in interface has them. Several with no serial
  (two identical sticks, a PID changed to another's): no LEDs on them, said by `led list` and the notice, rather
  than the wrong device's. The real fix comes with `doctor`: it blinks one and asks which it is (Tester build).
- **Groups, the layout and brightness** ("The LED canvas" in "GUI", points 3, 5, 7):
  - Groups (changed in step 2: "The LED canvas", points 3 and 13): a device's groups in the bindings
    (`[[device.led_group]]`, `id = "g3"` counted per device, `name` unique on the device, case aside, `leds`); a
    profile's own copy in the profile (`[[led_group]]` with `device` and `copied_from`, the profile's counter, and
    `own_led_groups`). An LED in two groups is refused at load. An LED action or a mode's color takes `device` and
    `group = "g3"` instead of `led` (`LedTarget` in the model: an LED, or a group with its device).
  - **Pressed first, then own beats group (G7)**: at each update an LED set by an action keeps how strongly it was
    set, strongest first: its own action held, its group's held, its own `off`, its group's `off`; among equals the
    last wins (C10). **The game's go first**, over any press, own then group: an LED action (or a condition's light) in the stack of a game's
    input (a state that's on, a zone it's in), only while it's on: a look kept after it ("On each press", a toggle) ranks as a
    press's, so any press shows over it and the game's other state beats it. A game's `off` ranks as any `off`.
    In a mode's colors: per mode,
    its own color before its group's; across modes the first in the search order that sets the LED wins, through
    its group or itself (Combat painting group Weapons covers Default's own color for an LED in it).
  - **A group's color in the device's own colors** (set in "Set up LEDs"): the
    baseline takes a device group too, `color = "red"` in its `[[device.led_group]]`; an LED's own baseline color
    beats its group's (G7), as in a mode's colors. Resolved to LEDs (`Binding::baseline`) at Switch on and when the
    bindings change, never on an update; deleting the group drops its color (G8). Only the device's groups: a
    profile's copy lives in that profile, the device's setup doesn't see it.
  - The canvas's layout is the device's (step 2): `[[device.led]]` in the bindings, `led`, `name`, `at = [column,
    row]` (no `at`: not placed). The engine doesn't read it.
  - Brightness: a named color at `medium` or `dim` (`"medium red"`, `"dim green"`): each channel at 2/3 or 1/3
    (255, 170, 85: Virpil's levels exactly); `Color::brightness_levels` gives what the GUI offers (orange and
    purple 2, off 1).
  - **Performance**: a group's LEDs are looked up by its ID in the profile (no copy), each LED's rank in a hash
    map kept between updates. Benchmark with a group per device, a fifth of the LED actions and every mode on a
    group: real-sized and crazy user within ~5 % of before (noisy PC), the budget unchanged.
- **The LED action as lines, as built** ("The LED canvas", point 16; G14-G16):
  - `ActionKind::Led { setup, lines, off }`: `LedLine::Show { targets, show }` (LEDs and groups, any device) or
    `LedLine::Wait` (a time, never the game: a light on the game's own state follows it); `off` plays while the action isn't on (a toggle's "Press again"; empty: what's under). Never
    without a target.
  - **One plan per LED, at prepare** (`eval/led_plan.rs`, worked out again on every profile edit, groups resolved
    there): per LED its own lines if it has any, else its group's, for the whole action; a later line replaces what
    an earlier one shows from its time on (a sequence cut short there). One event: that look; several: one
    sequence. Each plan keeps its first line's time (`at`). The update only picks among plans, per LED, with the
    ranks (G7) as before.
  - **One clock for the action (G15)**: the engine keeps when its look started (pressed, or its `off`) and hands
    each LED its start (press + `at`) with the outputs (`Outputs::led_since`, a list pushed as the LEDs are set).
    `run` turns it into instants, the LED thread into its own clock; the planner counts a blink or a sequence from
    there, so an LED covered for a while rejoins in step. A mode's colors and the canvas's cover keep counting from
    their own change.
  - **An LED first named after a wait** isn't claimed before its time: what's under shows, and `next_change` wakes
    the engine then. Before a toggle's first press, `off`'s last step shows at once (a start doesn't play "gear
    going up").
  - **What's under a blink** (its second half when it has no color of its own): per contested LED the engine keeps
    the strongest loser's color, else the mode's (`Outputs::led_under`, sorted: only a real change reaches the LED
    thread); the planner shows it before the device's own color, else off.
  - **The file**: one line (and an `off` line on the same targets) in the short form, `to = { device = …, led = …
    (or group, or targets = […]), color = …, off = … }`; anything else as `leds = [{ targets = [{ device = …, led =
    … }, { device = …, group = … }], color = …, blink = "fast" }, { wait_ms = 4000 }, …]` and `leds_off = […]`
    (`blink = "slow"` 1 s, `"fast"` 0.4 s, both [default times](#default-times), or `blink_ms`; `blink_off`; `sequence`). A wait or a sequence step is
    **0.1 s to 1 min**, in the file and the editor; outside, the profile is refused with a message (to build).
  - **A group deleted (G14)** leaves the lines; a line left with no target goes, the action when it has none left.
    **A group missing (G16)**: the other targets light; the finding names the action's place (G11).
  - **LED presets, PC-wide** (point 16, as curve presets): `crate::led_preset`, read with the curve presets into `Presets` (its own store, `Presets::leds`: one file each
    in the presets folder's `leds\`, the deleted ones in `leds\deleted\`, the newest copy wins), an ID and a name unique
    on the PC (case aside), both lists and the toggle. The file: `format`, `[led_preset]` with `id`, `name`, `toggle`,
    `leds`,
    `leds_off`; only the device's own LEDs and groups (no `sequence`: a profile's). A linked action holds the ID
    (`ActionKind::Led`'s `preset`; `led_preset = { id = "…", name = "Gear" }` alone in the profile file) and, once `led_preset::mount`ed at
    load (wherever curves are: `profiles::load`, `check`), a copy of the lists and toggle, the groups through the
    profile's copies when it has its own (by `copied_from`); so the evaluator, the checks and the GUI read it as any
    LED action. A link to a deleted preset mounts from `leds\deleted\` as the button's own copy marked `was_preset`
    (written so: `was_preset = "Gear"` beside its own lines); a missing one leaves the lists empty (its LEDs dark) and
    a line for the session log. Save as preset (`save_as`: the profile's copies of groups back to the device's; a
    group of the copy alone refused), `link` (Load preset), `detach`, `update` (an edited preset on every linked
    action of a profile), a rename (the preset's file only), `delete` (marked copies), `uses` over profiles ("used by 3 buttons in 2
    profiles"): the core of each; the files and "every profile" are the app's, as for curves. **For the GUI PR**:
    the files (write, rename, archive), each operation over every profile, the orange finding for a missing preset,
    the orange "copied from deleted preset" line; an edit of a linked action goes to its preset (a stack edit of the
    copy is undone at the next load); a device group deleted edits the presets naming it too
    (`LedPreset::forget_group`, its file archived when it names nothing). Performance: nothing on the update path (a
    linked action is an ordinary one once mounted); the tests check every copy written, read and mounted again equals
    its preset.
  - **One rule for the modes' colors** (`Profile::mode_colors`): the engine's
    paint and the LED layer's lens both call it.
  - **Performance** (the three questions): (1) it runs on every update: the benchmark puts a fifth of the LED
    actions on a list of three targets and a tenth on lines (an LED and its group blinking, a wait, another
    device's LED). Same PC, same hour (2026-11-13): main 16.1 µs real-sized / 160 µs crazy user, one input per
    update; this engine on main's benchmark 17.2 / 174 (~7 %: knowing what's under each contested LED, the
    benchmark contests a lot), on the new one 19 / 185; every input per update unchanged (~50 / 445). (2) No new
    thread, wait or I/O. (3) The budget doesn't change.

### Brightness: one level for the cockpit

Night falls while you fly and what was fine at noon is harsh: **one brightness level for the whole cockpit, moved by hand,
each device following when it can**. The Loupedeck follows first; when another device joins later, no button and no profile
changes.**Tested in
daylight**: the level, how the lights scale on the Loupedeck and the DualSense. **Left to see at night**: step 1, a dim color and a signal there.

1. **A "Brightness" action on a button**, "Up" or "Down", a step per press. On any button or encoder of any device, set as any
   button action: its stack, its modes, its conditions, its short or long press. Never on an axis.
   **Held, it keeps stepping** after a short moment; an encoder's clicks are too short to get there.
2. **10 steps, 10 is full**: where it starts on a new install. It stops at the ends.
3. **Never black**: the lowest is the Loupedeck's own step 1 ("a good starting point"), to judge by eye at night. An LED that's
   lit stays lit: at the lowest steps a dim color keeps the least its device can show (G26).
4. **It's relative**: an LED set to "dim" stays dimmer than a full one at every level. The files and the LED canvas keep the
   colors as they were set; the level applies last, as they're sent. It applies to everything SideStick shows, app signals and Find my
   LEDs included: no exception.
5. **Who follows at first**: the Loupedeck's screen with its round buttons and **the DualSense's lightbar**.
   The DualSense's player LEDs only do on and off: they don't follow. A light nobody set is dark as today.
6. **Virpil's LEDs don't follow, for now**: the message they take holds 4 values per color (off and three levels), whatever the LED itself could do. A
   plain color could follow in three rough steps, a mixed one changes (a dim orange turns red). A device that says it can't leaves its LEDs as they are.
7. **The level is this PC's**, not a profile's: it stays through a profile switch, Off, a replug and a restart.
   In `settings.toml`, written once the hand stops, not at each step.
8. **By hand only**: no mode, condition or game value sets it.
9. **A slider in our own title bar**, the same level. It's the way out: a
   level left at its lowest at night, daylight now, while Off or in a profile without the action, where no button could raise it. It
   moves with the buttons. **A sun beside the cog, its slider on a click** (over a slider always in the bar); scrolling
   over the sun moves the level without opening it. Sketch: [docs/gui/brightness.html](gui/brightness.html).
10. **On and Off**: the buttons act while On, as any action; the slider always. The Loupedeck keeps the level On and Off (SideStick
    holds it both ways); the DualSense goes back to its own look at Off (G20).
11. **Offered only when a device can follow**: no sun and no "Brightness" under "+ Add" on a PC with Virpils only.

**Inside**:
- **The file**: `brightness = "up"` (or `"down"`), with its `press` and its conditions; nothing else beside it (no invert, pulse, toggle or repeat: held,
  it repeats by itself). On a real button only, as a cycle: never an axis, nor its zones (a lever resting in one would step on to the end), nor a game's input (point 8).
- **An action step asks, it doesn't set**: the engine counts the steps of an update (`Outputs::brightness`, up positive), so two buttons pressed together or a slider
  dragged meanwhile never fight. A press is a step; held, more after 0.4 s, then 5 a second (tested), until its release whatever its conditions and modes do
  (C1); a short press steps on its release, a long one past its time. Held at a start or through a dropout: nothing until a new press (X8, D16).
- **The held repeat has a wake of its own** in the engine's `next`, as a pulse: in the step-skip walk and the benchmark profiles.
- **Closing SideStick at a low level**: the device keeps its level, so full is sent before the close frame, and in `hand_back` after a crash.
  **After any crash**: `run`'s notifier hands back only the devices whose lights it set, On only. So while a Loupedeck is connected below full, On or Off, a helper of its own stands by
  (`dim_guard.rs`: the same `notifier` process, told the device) and puts the screen back to full when the app dies without a goodbye. At full, none runs.
- **A profile with the action is refused by older builds**: a line in the change log.
- **The level is the app's** (`brightness.rs`), one for the process, read from `settings.toml` (`[lights] brightness`) at the start and written a second after its last move
  by the device map's thread, or as the app ends; a write that fails is tried again each second, said once in the session log. An action and the slider move it where it
  is at that moment.
- **The scale is applied in the LED planner**, last, so only an LED that follows and shows something else for it is sent again. The engine's loop (On) or the window's
  controller (Off) wakes the LED thread. The Loupedeck's thread sends its screen the level (`0x09`), at each connection and with the round buttons' repaints after a plug
  (its boot may put it back to full).
- **"A device can follow"** is a Loupedeck Live or a DualSense in this PC's devices, not ignored, plugged in or not.
- **G26 is a floor per light, not per channel**: a color is scaled whole, its strongest channel never under the least its device shows, so a mixed color keeps its hue
  (the DualSense at step 1: a dim color's 85 comes to 8 or 9 of 255).
- The level lives beside the engine, not in it (the slider works while Off): an action asks for a step, the LED thread and the
  Loupedeck's thread follow. The scaling sits after the planner's color, so a new level sends every followed LED again and nothing else does.
- **Tested on the device**: the screen's level (`0x09`) **doesn't dim the round buttons**: we scale their colors ourselves.
  The device **keeps its level when a program lets go of it** and is **back to full after an unplug**: so the level is sent at each connection,
  and full again before SideStick lets go (after a crash too), or it would stay dim with nothing to raise it.
- The round buttons' curve is tuned beside the screen, so both fall together: an even scale may not look even.
- *The three performance questions*: (1) nothing on every update: a press asks for a step, a held one a few a second; (2) no thread and
  no wait of its own; the file is written off the engine's thread; (3) no budget change.

## First-run help

Most users are gamers, not developers, and JG's install (vJoy, HidHide, whitelisting) confuses many of them.
So the release app offers a helping hand on top of a robust core:
- At **first run**, the app runs **doctor**: checks vJoy (installed, enabled), HidHide (installed, our exe
  whitelisted) and the devices, and says in plain words what's missing and how to fix it, step by step.
- Then it leads to the pre-map (DESIGN.md "Pre-map"): a new profile, its devices, their vJoy devices.
- Doctor can be run again any time (it's also the testers' first step).
- It never changes vJoy or HidHide itself without the user's explicit action (good citizen rule).

### The doctor (Valentino), design

1. **User-facing it's "the doctor"**; Valentino is our name for it only (Clippy was a bad
   experience, keep it simple). No persona, no jokes: it is helpful, in three steps, **checking → report → how to fix**,
   and it uses the tools the GUI already has (notifications with their text and sound, tutorial tips, the overlay
   panels) rather than anything of its own. Its texts live in the translation files like all UI text; the CLI
   (`sidestick doctor`) stays plain English. It has **its own icon** (a
   stethoscope), **colored by the health check's status** (green / orange / red), and **its own window**, in the
   same style as the notifications and the tutorials.
   The footer keeps short words ("setup OK", "setup needs your attention", "setup broken: needs a fix"),
   the stethoscope stays in the window (point 9, step 2, "As built").
2. **The checks**, in this order (red blocks On, orange warns, a note informs; only what the active
   profile uses can block, as in go / no-go). **Notes have no color of their own**: with only notes, the icon is
   green with "N notes" (with this many checks, notes will be common; green means nothing to fix).
   - vJoy: (1) red: installed, driver enabled; (2) orange: the old abandoned vJoy rather than the maintained fork;
     (3) red: **another program holds a vJoy device the profile uses** (Joystick Gremlin open); (4) red: **a vJoy
     device lacks an axis or buttons the profile writes to**; red: **a vJoy change is running** (our vJoy control
     adding or changing devices), until it ends, no "anyway" (go / no-go's `VJoyChanging`, folded in).
   - HidHide: (5) **red: not installed, stopped or switched off** (without it the game sees both the device and vJoy;
     some users click before they read; "not answering" stays orange, a wait that passes and is watched,
     "A wait that keeps coming"); **switched off with no profile yet (first run), the game controllers we see count** (else, with no device used yet, first run would pass green; D26's first half); (6) **red: our exe not on
     its whitelist while HidHide hides a device the profile uses** (we can't read it), **or, with no device in
     use (a new user's start, no profile), while it hides any game controller from us**
     (orange would let a new user Continue onto an empty home), orange otherwise (it bites as soon as
     one is hidden); (7) **red: a device the profile uses isn't
     hidden from games** (more things
     refuse Switch on, knowingly). No profile yet (first run), it shows once the pre-map has made one. **Red only
     on a sure reading** (a false "not hidden" in red is a locked app, no "anyway"):
     HidHide's list read in USB's and Bluetooth's forms (D27); with an entry on its list we can't read, a device
     not found on it is orange.
   - Devices: (8) red / gray: a device the profile uses offline (required / optional, below); (9) red /
     orange: two identical devices it can't tell apart (no serial): no LEDs on them (a known LED brand) until "Tell them apart" is
     done; **red when one of them should drive a device the profile requires** (we don't know which one drives
     that part of the profile), orange otherwise (the blink question can wait); (10) a new device plugged in: its setup findings ("Axes to calibrate", "LEDs to set up"), never forced (no "Set it up?" of its own: "The missing helpers' planning pass");
     a device swapped for another unit: its axes to calibrate (yellow, above), its LED layout carried over when
     the model is the same; a unit coming back: its calibration restored, a quiet note (H4); orange: Windows'
     or the vendor's calibration also set (H5); **yellow: a device not calibrated yet, or with an axis skipped or not
     measured**, the setup offered.
   - LEDs: (11) a note / orange: LED interfaces, known / standard / unknown, an unknown one with "help us add it?"
     once; (12) orange: a vendor tool running that may fight us over the LEDs.
   - Administrator ([K1](EDGE_CASES.md#output-risks)):
     orange: **SideStick runs as administrator** (never needed, and it breaks the single
     copy); orange: **the game in front runs as administrator**, so our keys and mouse can't reach it (vJoy still
     does). Its words say what to do, short: **Start
     {game} normally**, then one line why; ours: "Close it, then start it normally".
   - Last session: (13) **orange: a crash file from the last session**, "Send a report?" with the report flow
     (gently push the user to help us debug).
3. **Two depths of check**:
   - **The light check**: at each start, on each device change (after the burst settles, ~500 ms) and each time the
     doctor's window opens. Read-only and fast (driver queries, the device list, HidHide's config), allowed while On.
     It sets the icon's color; a change in its result is a notification (a check that keeps passing
     never is).
   - **The checkup**: the deep probes and each unit's baselines ("The missing helpers' planning
     pass"; calibration and LED setup are the setup findings'). **The checklist is mandatory on first run** (if
     the setup is bad, nothing can run anyway; an exception to "never forced"); **the setup findings are help, the
     user's choice** ("Later" leaves a note), offered again for a new device. The checkup: from its row's "Run",
     never forced; **first run offers it, skippable** (a baseline from day one). **Never while On** (it moves outputs, blinks LEDs).
   - **A red flag while On**: in game, only what's already designed (sound, overlay, LEDs). The app never goes Off by
     itself (go / no-go (e)); once Off (the user's switch, or the fail-safe on a real failure), the doctor assesses.
     **Its window opens only when it has something more to say** than the notification already up (red ones stay
     until clicked): a test to run, or a diagnostic useful to the user (e.g. "the WarBRD dropped 3 times this
     session: try another USB port or a powered hub"). Otherwise, nothing more (forcing it would be intrusive
     for nothing).
   - **Dropouts**: a device that dropped several times this session ("the WarBRD dropped 3
     times: try another USB port or a powered hub") is live health, but the app already counts them, so it comes
     now: **an orange notification once Off**, and **an orange finding on the Devices line with
     "Got it"** until live health takes it over (point 9, step 2, "As built").
   - **After a crash** (the whole GUI closed): at the next start, **the doctor's window always opens**, recapping
     what happened in plain words, with suggestions or tests when it has some, and "Send a report?" (13).
4. **Fixes: the doctor guides, the user changes**. Each failing line has: the fix in plain words
   (a screenshot for a manual step: HidHide's whitelist, SmartScreen); one-click helpers that change nothing
   themselves but "Turn vJoy on" (its click and Windows' admin prompt are the user's action) ("Open HidHide", "Open the pre-map" (the pre-map's second part, much
   easier to understand and to set up for our needs than vJoy's own configuration tool), "Copy our exe path", "Open the guide" at the right section; the holder named in the
   card's title, "Joystick Gremlin is using vJoy 2. Close it to use this profile.", with no button);
   the light check re-runs when the window gets focus back, a device comes back or the window opens (no "Check
   again"). **No "fix it for me"**,
   and **we never drive HidHide**.
5. **The doctor's window** (sketch `docs/gui/doctor.html`): opened from its icon (bottom left in the
   status bar); **centered, always the same size, using the room the GUI has**, over the darkened GUI like the
   tutorials. **It doesn't open while On** (the light check still colors the icon); and while it's open, Switch on
   is underneath, out of reach. Top to bottom: the stethoscope in the status color and one summary line ("2 things
   to fix · 2 notes", "All good · 2 notes"). **The cards open under their line, in the window** (point 9, step 2):
   **one status row per check group** (vJoy, HidHide, Devices, LEDs, Checkup; Last session at the top,
    [doctor-rows.html](gui/doctor-rows.html), the style guide's "Status row"): its level's sign on its
   left (a gray ring while it waits its turn, a spinner while its check runs), the group's name, a short state **against the right end, before the badge** (as the waiter's rows), and a **badge** when there's something to see: **"Fix" if red, "Review" if orange or yellow**, "See" for a group with only
   notes (a yellow problem never sits there with nothing to click; the badge is its
   level's, from the levels' one table, no group picks its own), "Run" for the checkup; **no "OK" badge** (the sign says
   it, a badge is a quick "something to see" mark). The badges end on one line, right, a chevron after them; a
   click on the row opens its cards inside it, below the line, with room above them, **no sign on a card** (its row
   has it); under them, only when a card sends the user to HidHide or our
   vJoy control, "Fixed something in HidHide or vJoy? The doctor checks again as soon as you come back here.";
   The cards (the fix, its helpers; the blink question) come worst first. A group with several problems shows its worst on the line. Notes sit on their group's line
   ("3 online · 1 note"). "Done" bottom right, the report's bug just before it. First run's "Continue" and "Close for now" **in Done's place, bottom right** (on the summary's line they made first run look like a window of its own; it's the same window, first run a flag on it). Helpers merge when one follows the other ("Copy
   path and open HidHide"). First run: the
   same window, mandatory until the checklist passes, then "Continue" to a new profile (point 9, step 3). After a crash or an
   Off diagnostic: its card under "Last session" (or "This session"), which sit above the checklist at all times
   (point 9, step 5, "The block, as built").
6. **The lines' order is fixed**: vJoy, HidHide, Devices, LEDs, Checkup, always (Last session
   sits at the top of the window, never a line; the Administrator checks get a line too, after LEDs);
   nothing is lifted to the top (each group in the same place: the eye learns it; the icons' colors draw it).
   **A check that depends on a failing one waits**: a gray dashed icon, "waits for vJoy", no button (e.g. "the
   profile fits vJoy", check 4, with vJoy missing); only real dependencies wait, the rest checks on its own. On
   first run, the red lines light top-down: the first "Fix" is always the one to do first.
7. **How it's built**:
   - **Its own crate, `crates/doctor`**, like `game-detect` (logic and threads kept consistent across helpers): a
     pure part (the checks, their order and dependencies, the severity rules, the result type), tested on Linux
     with fake setups; a `windows` module with the real probes behind a trait.
   - **Typed results, never sentences**: each check gives its status (OK, note, orange, red, "waits for X"), a fix
     key and its helper actions (`CopyPathAndOpenHidHide`, …); the GUI translates, the CLI prints English.
   - **Go / no-go reads the doctor**: one source, no duplicate checks.
     The reason On is refused is always the line the doctor shows red.
   - **Probes are read-only**: vJoy through its DLL (installed, enabled, version, each device's axes and buttons;
     "busy" plus the owner's process ID gives "Joystick Gremlin is using vJoy 2"); HidHide's config (whitelist,
     hidden devices) read through its driver, **with no consent dialog** (reading changes nothing, nothing leaves
     the PC); the devices from the input crate. **Never dependent on reading HidHide**: if the read fails, no red
     from it; check 6 is still caught another way (Windows lists a profile device as plugged in but DirectInput
     can't see it: hidden from us) and check 7 becomes a note ("couldn't read HidHide's settings: check by hand").
     **Reading HidHide needs no admin rights** (read-only probe, HidHide 1.5.230, driver
     1.4.181, a normal user): open `\\.\HidHide` with `GENERIC_READ` (with no access asked, the requests are refused,
     error 5), then `DeviceIoControl` with `CTL_CODE(0x8001, f, METHOD_BUFFERED, FILE_READ_DATA)`: f = 2052 "active"
     (an output buffer of exactly 1 byte; 4 bytes is refused, error 87), 2048 the whitelist, 2050 the blacklist
     (call once with no buffer: it returns the size; then again with exactly that size; each a list of
     NUL-separated wide strings: full device paths of programs on the whitelist, device instance paths on the
     blacklist). Only the "get" requests, never the "set" ones (2049, 2051, 2053). Older HidHide versions may differ:
     the fallback above stays.
     **HidHide's window open is "busy", not "unreadable"**:
     HidHide's driver takes one reader at a time, so while its
     own window is open our read is refused, exactly when the user is fixing things there through "Copy path and
     open HidHide". Then: **no level change and no notification**; the line keeps what was read last, with one quiet
     gray line under it: *"HidHide's window is open: SideStick reads it again once you close it."*
     Read again when our window gets the focus back and when HidHide's window closes
     (its program gone from the process list we already take: nothing on the hot path). "Unreadable" stays for a
     real failure, the window closed. Told apart by the error the open returns, HidHide's
     program running as the fallback. **As built**: a refused read while `HidHideClient.exe`
     runs is "busy" (its error, logged once: 0x80070005, "access denied"); the last good reading stands, the gray
     line on the HidHide line, never a notification; while busy the doctor reads again every 2 s (that covers the
     window closing and the focus coming back). Busy before any good reading: the gray line in the "unreadable"
     note's place, hidden devices still caught another way. **Busy after a "not whitelisted" reading**: the user is most likely fixing it right now, so the
     whitelist's card says **"HidHide is still open"** ("once SideStick is on its whitelist, close HidHide's window")
     instead of the stale "not whitelisted", at the same level (it still holds first run), and the gray line goes
     (one card says it).
   - **Runs only when needed**: app start, major device changes (a device lost, a new one; after ~500 ms of calm),
     the window opening. A short-lived thread; its time in the session log. Performance: 1. not per
     update; 2. a thread and driver I/O, off the engine's path, timed in the session log; 3. **no budget change**,
     except a little over budget accepted while it diagnoses or runs the checkup, Off only (nobody is
     playing then).
8. **The details, as built in the pure part**:
   - **The waits**: vJoy's checks 2-4 and the checkup wait for (1); HidHide's 6 and 7 wait for (5). A check
     waits when the one it depends on is orange or red. A line shows its worst finding; it shows "waits" only when
     all its checks wait (the vJoy line is red with 2-4 waiting, the checkup's line waits for vJoy).
   - **(3)**: a vJoy device the profile doesn't use, held by another program: yellow (it doesn't
     matter to us, but it's a weird setup, likely a user error waiting).
   - **(4)**: a vJoy device the profile writes to that isn't configured at all is red too, a line of its own.
   - **(6) / (8)**: a device hidden from us (HidHide hides it, our exe isn't whitelisted): the fix is said under
     HidHide (red), never as offline under Devices; Devices gets **one orange line pointing at it**, "N out of sight:
     see HidHide", counted in the summary but no notification of its own (one story, HidHide's), and home's card of
     such a device says orange "hidden", "Hidden by HidHide → see the doctor".
   - **(7)**: HidHide's switch off: **one** red card, "HidHide is off: your N devices are visible to games" (one app to set up, one card), not one per device.
     **A device not hidden says it on its card**: a line in the card's band, red
     (orange on an unsure reading), "Not hidden from games → HidHide", its hover (a sky blue hint) saying why (each input counts twice); a
     click opens HidHide and the doctor on its HidHide line, the cards open. Not during first run's hard stops.
   - **(11)**: a known LED interface: nothing said; a standard one: a note; an unknown one: orange the first time
     ("help us add it?"), a note once asked.
   - **The checkup**: never run or "Later": a note on its line; its "Run" button always there unless it waits.
     (Its checklist is mandatory on first run, point 3: only the interactive part can be put off with "Later".)
   - **Switch on** (go / no-go, reading the doctor): refused by any red. "Switch on anyway" only when every red is
     a required device offline (or a preset missing, or a broken condition) and another device the profile uses is online (as go / no-go
     does), and only through the confirmation (go / no-go (c)).
   - **"Things to fix"** counts red, orange and yellow (the one list, GUI "Levels"); blue and gray apart.
   - **A change is a notification**: a finding is known by what it's about (its check plus the device, product or
     program), not by its severity. Something **appears**, **gets worse** (orange → red) or **is fixed**: a
     notification. Something only **calms down** (orange → note, e.g. an unknown LED interface once asked): no
     notification, its card just updates. A check that **starts waiting** keeps what
     it last found, unseen: neither fixed then nor new when it runs again (vJoy 2 held,
     then vJoy disabled, would give a false "fixed").
   - **Every toast has a home: the bell, the doctor or the device's stethoscope**.
     All three toast, stack, ask and change in place as
     any (in game too); only the bell's leave a line in the notifications' column and color the bell. A toast timed out,
     clicked away or pushed past the stack goes to its home: a line in the bell's column for an event; for the others,
     nothing more (their home already shows it).
     - **Events, the bell's**: a device's connection (offline, back, gone, missing at the start, **whoever says it**: the
       engine while On, the doctor while Off, so one toast never changes home halfway and the bell gets the "back" Off
       too), a profile switched, switched off by itself, an edit refused, a crash. The bell is the history: what
       happened.
     - **Setup, the doctor's** (its cards and the footer): a setup finding found, worse, better or fixed (vJoy, HidHide,
       the devices not answering, an admin game…), "dropped N times". The doctor shows the setup as it is now; a finding
       fixed meanwhile leaves no trace in the window (the session log keeps it).
     - **Health, the device's** (its stethoscope, its file): spikes, and whatever live health watches later; a click
       opens the device's file, whose History keeps the past sessions ("Live health, its first case").
     The sort is by what the notice is about, not by who sends it; a new kind of notice says its home. **As built**:
     core's `Notice::home`, every kind named; a doctor's toast leaves nothing
     behind once gone, "Clear all" leaves one still up (an asking toast waits for its answer). A doctor's finding is one
     story per check and subject (`Notice::Setup` carries its check), as the doctor pairs them.
   - **A wait that keeps coming becomes a finding** (vJoy not answering again and again in a
     session warrants an orange card, so the footer shows it), **as the
     dropouts do, one rule**: something that keeps happening this session. **Which waits**: vJoy, HidHide or the devices
     not answering, Windows not listing the devices; not "vJoy is being changed" (the user's own doing), and a device
     offline is the dropouts' already (D15, D25). **The numbers**: 3 times or 9 s in all in a session, a starting point.
     **An orange card** on its line (vJoy,
     HidHide, Devices), with **"Got it"**, cleared until it comes again; the count starts again each session. **Once its
     card is up, that wait's own toasts stop** (a burst of toasts and a card is noise); the footer still shows a wait while
     it runs. Its words, one per wait with the fix's hint: "vJoy didn't answer 3 times this session". Counted by the doctor from its own findings, On and Off: nothing on the hot path. **Said once Off**, like the
     dropouts. **As built**: the counter in `sidestick_doctor::waits` (from each
     report's checked findings, a waiting check's carried ones aside); two new checks, `VjoySteady` and `HidHideSteady`, the
     devices' waits on `DevicesSteady` with the dropouts, one card per wait (`Subject::Wait`); the 9 s counted at a wait's
     end; a story's next turns said only when its start was (by its story, check and subject: both devices' waits are one
     story, a device's own offline finding on the same check another); a card that moves asks
     one more light check. Its title says the count or the seconds, whichever crossed ("vJoy went 9 s without answering
     this session"), never "0 s in all".
     **Watched all session**:
     **every light check's probes get the
     launch's time limit** (`PROBE_WAIT`, 10 s); a probe past it is "didn't answer" at any time in the session, its late
     answer its end, as at launch. A vJoy that freezes mid-flight is then said, not only counted. **Off the hot path**: the
     light check runs on its own thread, never the engine's loop; a hung probe holds only that thread, and **one probe of a
     kind at a time** (a hung one isn't started again on top; its answer, late, ends the wait). The three questions: not
     on every update; no wait on the hot path (the engine's loop reads two flags, nothing more); the budget unchanged.
     **As built**: a hung driver call can't be cut short, so a timer on the
     check's own thread isn't enough: **each probe kind runs on a worker of its own** (vJoy, HidHide, the devices, the
     administrator: up to four short threads per light check, the launch's too), at most one of a kind in the process
     (`sidestick_doctor::slot`), and one light check at a time. A hung probe keeps its worker; the next checks wait on it
     (10 s each), and while one hangs the doctor looks again every few seconds, as with HidHide's window open. Its late
     answer ends the wait and asks one more check (it was made with an older check's inputs). **The 9 s count from when
     the wait is said** (the report that finds it) to the report that finds it gone, not from the probe's start: what the
     user saw.

9. **The Windows part, in five steps**:
   1. **The probes, the CLI and the light check**: the read-only probes (vJoy, HidHide, devices, LEDs, the admin
      checks), `sidestick doctor`, the light check inside the loading screen; the engine's notices for the same
      things go (`DeviceMissing`, `HiddenByHidHide`, `LedSoftwareRunning`, the admin ones). **`DeviceOffline` stays**
      (the mid-flight dropout's alert, faster from the engine): **the engine feeds
      the doctor** (who's online, the dropouts), the doctor never lists devices on its own. **The game in front's
      admin check re-runs when the game in front changes**, a notification on a change. **The
      Administrator line sits after LEDs**, before the Checkup.
      **As built**: the doctor's findings reach the user as
      one notice, `Notice::Setup` (its `Problem` in core's `setup` module, so a notice can carry it), replacing
      `DeviceMissing`, `HiddenByHidHide`, `LedSoftwareRunning`, `KeysBlocked` and `RunsAsAdmin` (their settings.toml
      keys still read, as `setup`); only a red one found or worse plays the alert in game. At the start, only
      what's to fix is said; then what appeared, got worse or was fixed (a note gone says nothing); the last session
      and the checkup say nothing yet (`run` says the crash itself; the checkup comes with the window). A
      required device away is said again as the game comes to the front, as before. The light check runs on a
      thread of its own once its inputs (the device map, the profile, who's online, the program in front, a vJoy
      change) stay the same for 500 ms: the window's controller runs it while Off, the engine while On, one last
      report per process between them. **A program started later** (the LED software) is
      seen as it comes to the front while On, and when the window gets the focus back while Off (point 4); no
      timer. A device that dropped while On is the engine's to tell (offline, gone,
      back), not the doctor's. Our own process holding vJoy isn't "another program". HidHide: a device hidden when
      its VID / PID (and interface) are in an instance path on the blacklist; our exe matched on the whitelist in
      Windows' device-path form (`\Device\HarddiskVolumeN\…`); installed but stopped: orange, its other checks wait.
      vJoy: (1) also red on a DLL / driver version mismatch; the old vJoy = driver 2.1.9 or older; vJoy's checks
      wait while a vJoy change runs. The LED vendor tools count only when the profile or a device's own colors use
      LEDs. Not in step 1: the LED interfaces (known / standard / unknown, with the LED setup), the crash file line.
   2. **The window** (sketch `docs/gui/doctor.html`): go / no-go reads the doctor (`Report::switch_on`) **and the
      profile's own checks, both** (a missing preset, broken conditions, gone inputs, LED presets and groups,
      alone linked stay go / no-go's, beside the doctor's verdict), the footer's
      "setup" and go / no-go's setup line become links to it, the dropout notification.
      **As built**: the window is a modal over the
      darkened GUI, its size from the GUI's room (70 % of the width, the height less the bars), the same whatever it
      shows; one line per group (icon, name, state, button), "Done" bottom right beside the report's bug. **A line's button opens its
      cards right under it, in the window** (the same button closes them, the
      lines scroll): compact cards (a 14 pt title, the text with its helpers on the same line, right), **no "Check
      again"** (the light check runs again by itself: a device back, the window's focus back, the window opening). A
      line that's fine says what is ("3 vJoy devices, maintained version", "4 online", "4 out of sight: see HidHide"
      when HidHide hides them from us); one with something to fix, its worst card's title ("· 1 more"). **The footer
      keeps its words, no stethoscope** (the stethoscope only in the window and on each device's card, "Live health, its first case"): "setup OK", "setup needs your
      attention" (orange), "setup broken: needs a fix" (red); a click opens the doctor (Off; while On the hover says it
      opens once Off). **It says what's wrong now: fixed is fixed**.
      **While the doctor is open the setup toasts are hushed** (its cards say the same). **A
      helper whose flow isn't built is hidden**. "Open the pre-map" opens the pre-map; "Copy path and open HidHide"
      copies our exe's path and opens HidHide's own window (its folder from the registry). **When either fails** (the clipboard
      held by another program; HidHide not found or not started), a toast says so (the typed
      notices "Not copied" and "HidHide didn't open", their words in `en.toml`; the reason in the session log). **The Last session line is
      wired**: a crash file not shown yet when the app started makes it orange, its card with "Show in folder".
      A check that ends rebuilds home at once. **Switch on before the doctor's first verdict** (its first light check past its 1.5 s
      wait, or the start's look not in yet: `--on`, the tray's start, a quick click) waits for it, 10 s at most, then
      goes without it, said in the session log (a probe hanging
      for good can't keep the app Off). **Each problem in its own place**:
      the setup's findings are notifications (a click on one's toast opens the doctor) and
      the doctor's lines, **never in go / no-go's popover**, which lists the profile's findings only. **Switch on**:
      go / no-go reads the doctor (core's `Reason::Setup`, refused for good unless every red is a required device
      offline: `Report::switch_on`) and the profile's checks, both. **Any
      orange or red problem, the setup's or the profile's, asks first** in the "Switch on anyway?" dialog, outlined in
      the worst one's color, each problem in its own: Switch on anyway when it can go at all, Open the doctor when the
      setup is among them, Cancel; a red that can never go says "Can't switch on yet". Yellow and lower switch on
      at once. The first light check runs before home is first built (so `--on` and the tray's start read it), in the
      loading screen (~0.2-0.5 s on a real PC); a vJoy change's settle time after it ends is told to the doctor as a vJoy
      change running. **Dropouts** (from 3 in a session): an orange finding on the Devices line, On or Off,
      with "Got it" (cleared until the device drops again; live health takes it over later), and a notification once
      Off; counted by the engine while On, and while Off **only a device back within the grace (9 s)**: a longer
      absence is the user unplugging it. **Not counted: a dropout with its vendor's program in front** (D25): a Virpil device dropping while VPC software (VPC_JOY_SETUP.exe, which also flashes the firmware) is the window in front,
      or was **up to 3 s** before (a safety margin: once that program is closed, a dropout is a real one at once), is the user saving or flashing it: it still shows gone and back, logged with that reason, but **not counted**, neither in the finding and its notification nor in the device file's Connection row. **As built**: one foreground watcher for the app's life (the window and `run`, its own thread: a hook on front changes, a 250 ms recheck) records when a brand's `RestartsDevice` program is in front, as spans (`sidestick_doctor::vendor_front`), checked against the time the device left (Off: not its return); it fails towards counting (a span closes when nothing is in front or the watcher stops; no record counts). The session log says why on every dropout of such a maker's device, the gap included. **Off as On, two stages**: a device away less than the grace is orange
      (as the engine's "offline"), red "missing" past it (as "gone"); one already missing at the start is red at once.
      Each dropout and each dropout notification in the session log.
   3. **First run**: the mandatory checklist; then "Continue" points to
      "+ New" profile and its pre-map (below).
      **In detail**:
      - **What counts as a first run**: no mark in `settings.toml` (`[doctor] first_run_done`), written once first run
        is **completed**: the checklist, then a profile and its pre-map (an app closed or killed
        midway, the next start is still the first). An existing install gets it once too.
      - **Mandatory, with a way out**: the doctor's window opens by itself at launch (Off); "passes" = no red
        (orange shows but doesn't block). While anything is red, no "Done": a quiet **"Close for now"** **quits the app**
        (home without a working setup teaches nothing; the "+ New" and
        pre-map tips would be lost) and first run opens again at the next
        launch, until it passes. **No Escape during first run** before Continue (a stray key quits nothing).
      - **The startup choices** (the big overlay's Settings, Startup) are three ticks: switch on at launch (`[gui] start_on`), start in the tray (switched on), hide to the
        tray when switching on (kept there). "Start with Windows" comes with the installer (it needs
        an installed exe path). **The tray menu's "Startup" submenu** has the same three ticks. Saved as clicked; the tray
        one applies at the next switch on, the others at the next launch. During first run the startup choices are
        ignored (the window and the doctor come first; `--on` and `--start-in-tray` still count).
      - **First run goes on to a profile and its pre-map** (some users click before they read): after the checklist, "+ New" (or
        "Import…") then its pre-map are **hard stops**: home stays dimmed and nothing else opens until they're done, the
        tutorials only pointing the way. The way out stays the quiet "Close for now", first run coming back at the next
        launch (someone with no device plugged in yet can't do a pre-map). After the pre-map, a device the profile uses
        not hidden is red on its card and in the footer (HidHide (7)); the doctor doesn't open by itself. **Continue is shown grayed while anything is
        red**, its hover "Fix the red lines first".
        **How it ends**: **by state, not by the walk**: the mark is written once
        Continue was clicked this launch **and** the profile is pre-mapped (the chain's "mapped": a device in it, nothing
        left to pre-map, something mapped), so an Import counts and a tester with profiles already gets it at Continue;
        a red left then (a device not hidden) is said by its card and the footer, **the doctor doesn't open by itself**. **The pre-map cancelled**: the profile kept,
        the hard stop now on the pre-map (the next launch too, not "+ New" again). **During the hard stops, (7) waits**
        (a device just added isn't hidden yet: the pre-map comes first): no toast for it, nothing on its card, and go /
        no-go's frame doesn't open by itself ("Nothing on vJoy yet" would frighten a new user). **The chain's tips have no
        way round during first run**:
        no "Later", no "Close for now"; the add tip keeps its OK. The doctor's "Close for now" quits the app.
        **Known, as built**: a hard stop dims home only while its tip has something to point at
        ("+ New", "Add all" and the cards, the Pre-map button); with no device plugged in, nothing dims and home is free
        (first run comes back at the next launch). Menus count as covering (their popups sit under the shade).
      - **Continue** (outlined in the doctor's color: green, orange while notes are left) leads on to
        "+ New" and its pre-map (above). No "Move your sticks?" (step 4: no proof step, the calibration is the device's).
        Identical devices' blink question comes from the Devices line, not from the full check.
      - **Tested like a new user: the pretend switch**. The test PC is
        also a gaming rig (vJoy and HidHide never touched), so the doctor's probes are faked, not the drivers:
        - **`SIDESTICK_DOCTOR_FAKE`** (dev only, never in a release build's docs): `random` (a seed printed in the
          terminal and the session log), `seed:<n>` (a run replayed) or a list of named faults
          (`no_hidhide,old_vjoy`). The real probes run, then the faults are laid over their facts (a wrapper around
          `Probes`), so everything downstream (lines, cards, notifications, go / no-go, the footer) reacts as on a
          really broken PC.
        - **Fixing**: a fault clears once its helper was clicked ("Open HidHide", "Open the pre-map"…) and the
          window gets the focus back, as if fixed there: the whole path walked, fix by fix. A fault with no
          helper (a device to plug in) clears on "plug it in" in a dev-only line of its card.
        - **The start, random too**: a brand-new user (an empty app folder: no profile, no bindings) or a
          copy of a real setup (for the profile's faults).
        - **The faults**, at most one per check, consistent (no vJoy: its other faults off), weighted so most runs
          have one or two reds: vJoy not installed, its driver off, DLL / driver mismatch, the old vJoy, no vJoy
          device enabled, a device held by another program (Joystick Gremlin), a device lacking axes or buttons the
          profile writes to (copy only); HidHide not installed, installed but stopped, switched off, our exe not on
          its whitelist (with a device hidden: red), a used device not hidden, its settings unreadable; a required
          device away, an optional one away, two identical devices without serial (driving a required one or not),
          dropouts; an unknown LED interface, a standard one, a vendor LED tool running; SideStick as
          administrator, the game in front as administrator; a crash file from the last session.
        - **The rounds**: a few random runs in a row, judged as a newcomer would (the order of the fixes, the
          words, the helpers, how it feels).
        - **Safe by construction**: **in pretend mode, "Open our
          vJoy control" changes nothing** (it can add vJoy devices: a round walking the vJoy fix would really change
          a real vJoy and break Star Citizen's bindings, EDGE_CASES R6); it opens as usual, showing the vJoy devices
          as the faults make them, and its "Let SideStick do it" and "Open vJoy's settings" are faked (a moment, then
          fixed: as close as possible to the real thing, GUI clutter judged too); compiled into dev builds only (a
          feature or `debug_assertions`, not only kept out of the docs); faults **only add** problems, never hide a
          real one, so a pretend run never says "all good" on a really broken PC; the terminal and the session log
          print **the faults picked**, not only the seed. A round that switches on drives the real vJoy: Joystick
          Gremlin closed first.
        - **Then one true run**:
          the setup is really broken once and started fresh; vJoy's
          devices and the game's bindings backed up first (R6).
        - **The pretend switch goes once the doctor's whole module is done**: removed from the
          code, then true runs on a really broken PC, real scenarios this time. Until then it
          **can't hide a real problem, by construction** (some faults
          change the very fact a real problem comes from): the light check checks the real facts too, each check keeping
          the worse. A random run picks only faults that show on this PC's start (a red one must show a red: on a
          brand-new start, no profile, `required_away` has no device to take); a named one that shows nothing here is
          said in the terminal.
   4. **The full check**: **the calibration** (below), the LED setup (DESIGN.md
      "The LED canvas"), the app signals (the big overlay's App signals tab). (The step's name only: the doctor's "Checkup"
      row is the deep probes and baselines, "The missing helpers' planning pass"; what this step built is
      reached from the setup findings and the cards.)
      **No proof step, the calibration belongs to the device alone**:
      no "move your sticks, vJoy
      moving live" proof here: the live output's own
      tutorial at first launch already shows it.
      - **The calibration**: the device's, done once and for all, never waiting for a profile: from the
        device's card, the setup findings' "Axes to calibrate" (each device not calibrated yet). Ends for every
        axis; a rest band for every axis that springs back. **Three kinds of axis** (H10): **springs to the center** (a stick: a band in the middle), **springs to an end** (a toe brake,
        a trigger, most levers: a band at that end), **stays where left** (a throttle, a rotary: ends only, no band).
        **A best guess** from the capture, **the user tells us when we're wrong**. Axes only: buttons are never
        asked. **Stays where left until a spring is seen** (H10; guessing "springs" by default made
        throttles, left anywhere, come out springing): move 3 is for the axes that spring back only; an axis is
        a spring with **at least 2 rebounds** (a push of 10 % or more, then a stop back near its hands-off spot; move 3
        asks for 3 from each side), else it stays where left. Where it rests then says to the center or to an end.
        **Any kind may have a rest zone**:
        the kind sets the default (springs to the
        center: the measured band; to an end: at that end; stays where left: none, **"Add a rest zone"** on its card
        puts one for a detent, "Remove the rest zone" takes it away). **A detent's output**:
        flat at the value the zone's middle has on the straight line, each side straight from there to its
        end, so nothing jumps; **a zone over the travel's middle reads exactly as a stick's center**,
        each side straight from its edge to its end. Stored as a stick's band
        (`band = [a, b]` under `kind = "free"`); no zone is no `band` line, as before, so older files read the same. **Changing the kind resets the rest zone to that kind's default**, never a zone made
        from another kind's data (the capture's rest, jump and noise filter shape the zone only for the kind it found).
        **A rest zone is never zero wide**: with no data for it (a throttle switched to "springs to the center": its
        "rest" is where it was left, so the band was zero wide there, both handles on one spot, no drag possible:
        `Findings::suggested_band`), that kind's default zone: ±3 % of the travel
        around its middle, or 6 % at the end it springs to; the detent's "Add a rest zone" is the same ±3 % around the
        middle; a zone measured with no width at all gets 1 %, a narrow one really measured keeps its width; a dragged
        zone's handles stay at least 0.1 % apart. **Recapture some axes** (a few at a time, a mini-stick set up wrong): a "Capture again" checkbox on each axis's row, and the results'
        "Capture again" button runs the four moves for the axes ticked only, the others keeping their results (a stop
        with nothing measured keeps an axis's old one); none ticked, every axis. **The zoom**: the wheel scrolls the page, **Ctrl + wheel zooms**, a drag
        on the strip outside the zone moves the zoomed part (the curve editor has no wheel zoom: nothing to match there).
      - **How one device's setup works** (the onboarding's part comes after):
        - **Where: two setups, never chained**:
          **"Calibration…"** (it opens the saved setup too, not only the moves) and **"Set up LEDs"** in the device card's "···" menu, each only when the
          device has that part (no axis: no axes entry; LEDs: a Virpil, by its vendor ID: no list of models, below). **Two lines on
          the card** while unfinished ("axes not calibrated", "LEDs not set up yet"), **each a link to its setup**: the
          warning and its fix in one place.
        - **"Ignore this device"** (a gamepad, a wheel for another game, bound on
          sight): a flag on the device (`bindings.toml`), set and taken back from its card. **The card goes dim, its
          warnings and the doctor's watching stop, and the engine leaves it out completely** until the flag goes off
          (not opened, not read).
        - **Off only** (H13): Setup onboards a device, at first launch or a device added later,
          **before a vJoy device is applied to it** (the pre-map comes after). While On, the "Setup" entry is grayed
          with "Off only"; no capture ever reaches the game. **And no Switch on while a setup is open**:
          blocked completely, every
          way in, like a dialog that must close first.
        - **LEDs: no list of known models**:
          we only know a device's **brand** for sure (its vendor ID). The model is a
          guess, and too weak to rely on: Virpil lets the user change the product ID and the name ("LEFT" /
          "RIGHT", say), and a Virpil is modular, its LEDs depending on the grip and boards wired to the base, not on the
          model. So **every Virpil walks every address** in Find my LEDs, and
          "This device has no LEDs" (the user's click) is what says a device has none. The trimmed canvas stays.
          - **The LED canvas, trimmed for Setup**: one device only, so **no left column** and
            **no location bar** (the device's name is the whole setup's title instead); the header's "Find my LEDs"
            and "This device has no LEDs" kept, Back / Next in place of "← Home"; the canvas, its groups and the "Not
            placed" tray as today; the side panel kept whole, **the color square too**: the device's own colors, the
            baseline every profile starts from (point 10's "Set up LEDs" colors, as built). **No app signals there**:
            app-wide, not the device's, and too much for a new user; they stay in the big overlay's App signals tab (point
            17), found once the user knows the app.
          - Find my LEDs' order: every address in the device's order (`onboard` and `slave`
            first would take 6 rounds instead of 8: not worth a rule).
        - **Axes, first a few slides of text** explaining the process, with "the less the vendor's app does, the
          better" said again there (first said in the onboarding's opening words).
        - **Then the capture, four moves, all axes at once**: (1) **hands off**, 6 to 9 seconds (long enough for a slow device
          to open and still give seconds of readings): where each axis
          rests and its noise; (2) **every axis to its limits** (each axis's bar fills as its ends are reached);
          (3) for **the axes that spring back only** (H10: a throttle is left alone), **push and let go a
          few times from each side**: where it settles from each side makes the rest band (one hands-off moment can't
          see a band that sits off center); an axis left alone doesn't hold the move up. **Move 3 as built**: its words ask for the spring-loaded axes only, the others left alone (a throttle, a rotary); an axis not let go reads gray, "left alone: stays where you leave it"; the counters count rebounds only (one rule with the analysis, `calibration::rebound`); Next is the main button once an axis was let go and each one let go has its 3; **Next with no axis let go asks first** ("No axis let go": every axis will stay where you leave it, no rest zone around its center and no deadzone check there; "Go on anyway" / "Go back"). **Move 4 asks every axis, free ones too** (a free axis may have a detent worth a zone); (4) **slow moves around
          the rest zone** for a few seconds, which make the jump check reliable (a fast sweep can look like a jump: the
          check looks for values never seen near the center although the stick crossed it many times). **Stop**
          at any moment: the user may skip all of it and ignore our suggestions, their right and their
          responsibility.
        - **What the engine looks for**: centered or one-sided, a jump or a center held exactly (a vendor deadzone), noise, ends not reached.
        - **No waiter after the capture** (no processing time, so a waiter is useless): the results show at once.
        - **The results: the device's axes view**: every axis with its range drawn as in the curve editor, the
          band, jumps and noise marked on it, **a green tick or a warning sign per axis**. The user applies or
          changes our suggestions there ("no, this one is one-sided", the band's edges dragged; the band may sit off
          center: a Z-extension). **The view is the one to reuse**: live health's findings later show in it
          the same way (the problem on the range, a warning sign on the axis). **The findings get colors or markers
          of their own**, apart from the levels (red keeps meaning "blocks"); picked in the sketch.
          **A profile made before the calibration** (H12): its zones and splits are kept in % of
          travel, which is now the calibrated travel, so they move a little. The results warn in a line on such an
          axis, possibly pointing to the zones concerned. Nothing more: no rewrite of the profile.
        - **The rest band = the deadzone the calibration captures**, plus a small margin by default (a
          small % of an axis gives leeway; much more is feel, the profile's): where the stick settled from each side,
          widened by its noise, plus the margin. **The margin starts at a quarter of the measured band on each
          side** (a quarter of 0.1 % is not much), tuned by trial in testing; the user
          drags the edges anyway.
        - **A jump is linearized**: the first value after the jump is the new 0 %, a straight line from
          there to the measured end, each side on its own: no jump, no step. The data inside the jump is lost (the
          device sends nothing there), so the advice stays "set it to 0 in the vendor's app". **Softening is the
          profile's curve**, never the device's.
        - **A center held by the vendor's app**.
          Caught (a centered axis at exactly its center in
          10 % of the capture or more, **and while it moves, exactly 0 at least 4 times as often as any other value near
          the center, on a fine stick (40 distinct values near the center or more)**:
          a coarse stick, 256 steps (26 values near the center), rests
          on a step that reads exactly 0, even while the other stick moves; VPC's sticks show 161 to 2 600 values there,
          their deadzone's 0 8 to 60 times as often as any other) and said on the axis's line, with the advice to set it to 0 there. **Our rest zone
          is measured and applied on top all the same**: we still
          catch what the vendor's app missed (a test showed vendor deadzones not as good as ours). Its width can't be measured (the device sends the same value all through it).
        - **Two things, two places**: the device's calibration fixes the device at the root (rest
          band, ends, jump); **the profile's deadzones stay** in the curve editor, for feel and habit, and for a
          user who skips the calibration.
        - **An axis that doesn't move at all at rest is held, not perfect** (H19: a
          WarBRD's 0.00 baseline came from VPC's Dynamical Deadband, on during its calibration): no noise at all during
          hands off gets the vendor deadzone's kind of hint, "{axis} doesn't move at all at rest: a deadzone or deadband
          in the vendor's app? Set it to off or 0, then calibrate again." (like `jump_line`).
        - **Noise is reported, never repaired** (repairing a device isn't our job): "Rz is noisy and
          may not behave as you expect", with the number. The suggested fix, **changes up to the measured noise's
          whole spread ignored**, only if the user takes it (half of it would let the jitter go on
          between the two extremes); with it, the rest band covers at least the rest ± the filter, a dragged edge stops
          there (a value kept just past the band would leave the output off 0). One comparison per update: in the
          benchmark profiles.
        - **Calibrated, per axis**: at "Apply" on the results. After a Stop, the axes with full data get their results,
          the others read "not measured". An axis is done when measured or **skipped** by the user; **a device with a
          skipped or unmeasured axis, or never calibrated, shows yellow on its card** ("one or more axes not
          calibrated": it allows for a lazy user and still reminds them their setup isn't as good
          as it could be). **It turns orange** when live health (later) catches an issue on such an axis;
          orange stays the most a health finding gets (H9).
        - **"Ignore this axis"** ([H25](EDGE_CASES.md#device-health): a tester's dead Z sensor
          kept the card yellow for good): in each axis's opened card on the results, beside Skip (the results
          open the first axis left to do by themselves, so the user sees it), **apart from Skip** (Skip is "not now" and
          keeps the yellow; Ignore is "dead or unused"). Ignored: no yellow from it, no doctor or live health check on
          it, gray in the results and the device view, unticked any time. An axis that doesn't change by one count in
          the whole capture gets "No reading at all from {axis}: a dead sensor?" beside the box, **never ticked for the user**. A profile still mapping it: flagged in the findings where it makes
          sense, nothing more.
        - **The engine, as built** (`crates/core/src/calibration.rs`):
          - **Stored per axis** in `bindings.toml`, on the device's raw scale (-1 … 1), never in % of travel:
            `[device.axis.x]` with `kind` (`centered`, `springs_low`, `springs_high`, `free`), `ends`, `band` (none on a
            free axis) and `filter` (left out when off), or `skipped = true`. **Where the live travel starts and ends
            on each side** is the whole model: a vendor's jump, once applied, only widens the band (the first value
            past it is the band's edge).
          - **Applied first**, in the run loop as each reading comes in, before hold, merges, zones, conditions and
            stacks: from there on, % of travel is the calibrated travel (H12). Per device, built when it opens (its
            noise filters start afresh); never changed while On (H13). On an update: a compare for the filter, then a
            piecewise line, per calibrated axis. Benchmark: every axis of every device calibrated, +3 to 6 µs on the
            real-sized profile (most of it the benchmark copying the readings, which the run loop does anyway).
          - **The step skip**: when no input value changed after calibration, the run loop skips the step. A
            calibrated axis at rest sits in its rest band (one value), so a device's noise costs a read and a compare.
            **As built** (`crates/core/src/eval/skip.rs`):
            - **The gate** (`StepGate`, in the core so its test runs the code the loop runs) keeps the last step's
              inputs and outputs (two input buffers swapped on a step, never cloned) and skips only when the inputs
              equal them, the evaluator's own deadline read at that step isn't reached (a pulse, a long press, a
              macro's next step, a device's grace, an LED line), and nothing else touched the evaluator since (a
              counter: a profile switch or edit, the game away or back, macros stopped).
            - **Always a step**: while anything eases (smoothing not settled, an axis handover), after a mode change
              (the next step works out the stacks in charge), while a blink shows a sequence's color under it, after
              a wheel step (a click per step), while Hold inputs feeds or just stopped feeding, after a profile switch,
              and once the last step is 20 ms old (a net, by time: a chattering device leaves no wait full; at most 50
              steps a second).
            - **The vJoy write stays** (it only sends changes, and its retake of a lost device runs there), as do the
              keys, the keep-alive, the notices, the LEDs and the live views, from the kept outputs.
            - **Two exact landings** the skip needed (behavior unchanged): a smoother within 1e-4 of its input lands on
              it (it crept by less than that, a few vJoy counts at most), and an axis handover's last step gives its
              value exactly (one rounding off before). A skipped wake moves on the clock of the smoothers the last wake
              moved, as a step would (one whose device is in a brief dropout keeps its own), so a move after a long rest
              eases from the last wake, not from the last step.
            - **Its test** (`crates/core/tests/benchmark.rs`, "the step skip changes no output"): the same inputs and
              irregular wakes through an evaluator stepped every wake and one behind the gate, over the real-sized
              profile plus a wheel step, a macro pressing a device button, a long press, a smoothed axis and a mode
              handover, temporary and hard modes, a hat, the game away and back, a device through a short dropout and
              past its grace, the smoothed axis's device through short ones; the same outputs at every wake. Six walks
              in every test run, ten long ones and the crazy profile in the release benchmark. Each check of the gate
              removed on its own makes one of them fail, but the two bumps of the change counter for the game leaving
              (macros stopped, away), which cover each other; the handover's exact landing has a test of its own.
            - **Its numbers**: an update with nothing changed costs 2.7 µs on the real-sized profile (a step through the
              gate: 27 µs, 2 µs of it the gate's compare);
              the minute line says `N of M steps skipped`, `run --stats` `skip N %`. The thinking time counts every
              update, skipped ones included.
            **The noise filter isn't suggested more often**:
            the bar stays at 0.5 % of travel; the session log's minute lines (updates, CPU) say after the
            skip whether axes with no rest band (throttles, sliders) still cost too much.
          - **The capture's analysis**, off the hot path, at "See the results": an axis that moved less than 10 % of
            its travel in move 2 isn't measured; **noise** = half its spread in move 1, its spikes left out ("Live health" point 11) ("noisy" past 0.5 % of travel; the filter is the whole spread);
            **ends** = the value reached by at least 3 readings (a lone spike doesn't count), brought in by the noise
            so a full deflection reads 100 %; "not reached" 1 % short of a stop; **settles** in move 3 = 150 ms still,
            each after a push of 10 % or more: back near the rest or not gives the kind (a tie reads as springing; no
            push at all: the kind from where it rests, middle or an end); **a jump** = the first value past the rest on
            a side, at least 2 % of travel away, crossed 3 times or more in moves 3 and 4. Thresholds tuned in testing.
      - **A deadzone set in the vendor's app** (a jump from center to a few %): a device issue to resolve
        once and for all. The calibration sees it and says so on the axis's line: we recommend setting it to
        0 in the vendor's app, ours does the same and each profile tunes it; we apply on top meanwhile. **The advice
        lives where the problem is seen**: that
        line, the doctor's H5 (orange when the vendor's deadzone and ours stack, a note when only the vendor's is
        set) and a recipe ("Should I set deadzones in VPC software or in SideStick?": vendor deadzones 0, curves
        linear, **smoothing off**, VPC has a smoothing per curve too; ours is the profile's, per
        axis, O16). The goal stands: the vendor's app for firmware only. What the calibration can't see: a vendor
        curve (an S-curve looks like a stick); it sees a jump and a capped range.
      - **Onboarding made strict** (some users click before they read). Besides the HidHide levels and first run's hard stops above:
        - **The levels' legend, right after the opening words** (and at the top of the doctor's first run): one line
          per level, its sign, color and meaning: red "must be fixed: no Switch on until it is"; orange "important to
          fix, but it can work meanwhile"; yellow "to do when you can"; blue "for your information"; gray
          "a note"; **green "all good: it works"** (every level, the style guide's Levels table as its base,
          each with its sign). The style guide's piece: "The levels' legend".
          **As built**: in the opening words' tab under its paragraphs; **on the
          doctor's first run, a splash of its own** before the doctor, closed only by "OK,
          I get it", once a launch while first run lasts (`opening_ui::levels_legend`).
        - **Show, then do: a screen before each manual step** (a tester's first reaction
          to HidHide was to work it out by trying, not to open the guide): installing vJoy, installing HidHide, the
          whitelist, hiding the devices. A screen of the guide inside the app, **the drawing first** (the guide's,
          docs/guide/img), three short numbered lines, then **the button that does it at the bottom** ("Copy path and
          open HidHide"…): the click is the "I got it", no extra click to skip. **Back from the other app**, the same
          screen says what changed (whitelisted ✓, 2 of 3 devices hidden) or what's still missing, with "Show me
          again". The user learns what was done, not only that it was.
          **The drawings have no words in them** (translation; they are the guide's own
          pictures): numbered marks
          matching the screen's numbered lines, the words from the translation files on the screen; the same wordless
          drawings in the guide, their words under them. **Proposal for the format**: SVG shown by
          `egui_extras` (resvg; checked by `cargo deny` and on a macOS build first), one source for the guide and the
          app; PNGs made by the release script if it doesn't pass. Back from HidHide, the screen waits for its window
          to close (the reading taken meanwhile is stale).
        - **The download link**: the README links the latest zip itself, not the Releases page:
          `…/releases/latest/download/SideStick.zip`. Needs the release script to upload a copy under that fixed name and
          tester builds no longer marked pre-release (GitHub's "latest" skips them).
      - **The onboarding, first run with step 4**. In the user's order: **the apps
        needed, then the setup, then play**:
        1. **The opening words** (the disclaimer), a screen of their own before anything else, **the language choice on
           it**. The gist: thanks; what the app does and **what it doesn't** (it doesn't repair a faulty
           device); recommendations (the vendor's app doing as little as possible: no deadzones, straight curves, no
           smoothing, **no extra buttons**);
           the two apps it needs, vJoy and
           HidHide, named only (their links and versions on the doctor's lines, where the problem is seen); **what
           leaves the PC: nothing unless the user sends it, shown in full first** (crash reports, shares; an update
           check, if it comes, said there too). **Completely true**. **Read again any time** from an About entry, **with the change log**; **two tabs**:
           "Disclaimer · What's new" at the first install, "What's new · Disclaimer" on a new
           version, when the screen shows again (the last version seen kept in `settings.toml`): not the whole disclaimer
           read again each time.
           **The words**:
           - Title: "Welcome to {app}"
           - "Thanks for giving {app} a try! It's a remapper for joysticks, throttles and pedals, built on the ideas
             of Joystick Gremlin."
           - "**What it does**: it reads your devices, shapes them the way your profile says (curves, deadzones,
             modes, macros…) and hands the result to vJoy's virtual devices. That's what your game will see."
           - "**What it doesn't**: fix a tired device. It measures each one and tells you what it finds, but a worn
             sensor stays worn."
           - "**A tip**: let your device's own software do as little as possible (no deadzones, straight curves, no
             smoothing). {app} does that part, the same way for every brand, which will give you more precise and
             consistent results."
           - "**What it needs**: two free apps, vJoy (the virtual devices) and HidHide (it hides your real devices
             from games, so they don't see everything twice). Don't worry, the doctor walks you through them."
           - "**What leaves your PC**: nothing by itself. If we offer to send a report, you see it first and you
             decide if it goes or not."
           - **In 0.9 and every version before 1.0**:
             "**This is a test version**: some things will break. Nothing in vJoy changes
             unless you click for it and HidHide is never touched. To remove {app}, follow "Removing everything" in the
             guide." (the guide's page is `docs/guide/remove.md`).
           **The change log**: `CHANGELOG.md` in the repo, built into the exe (the
           "What's new" tab) and shipped in the zip; per version **New · Fixed · Known bugs · Hunting** (the
           known bugs and the hunts going on); in plain words; English first, a French draft with the guide's. Its tone: "your game", never a game's name; the known bugs and hunts carried over in each
           build until fixed; no backticks inside bold (What's new shows them).
        2. **The scan**: the launch's spool-up waiter ("Loading at launch"), real work (the light check, the
           device map's look), so the shine costs no wait.
        3. **The doctor**, line by line top-down (as built, step 3). **No screenshots of HidHide or Windows** (their
           authors' work, like the manufacturer images): **drawings of our own** where to click, which don't go stale
           when HidHide changes; asking HidHide's author later is open.
        4. **The devices, once both apps are sorted** (vJoy installed, HidHide set up: the apps, then the setup,
           then play). HidHide is what the setup really needs (it hides devices and their LEDs from us until our exe is
           on its whitelist); vJoy isn't, but comes first anyway, for the user's order; **vJoy's devices are set up in
           the pre-map**, not here: two identical devices without a serial get the blink question first (or we'd set up the
           wrong one); then **two cards, axes first**: **"Axes to calibrate: [devices]"** on the Devices
           line and **"LEDs to set up: [devices]"** on the LEDs line (the LEDs have their own line),
           each walking its devices in turn (above). **Closing a setup without finishing ends
           the walk**: back to the doctor, the devices left still listed. Every
           step can be skipped, **we want the user to go through**;
           a skipped one stays yellow, never blocks.
        5. **"Continue" once nothing is red** (as built): home, and the **tutorials hold in a chain**: one points to "+ New" and waits for a profile ("Later" puts it off);
           the next leaves "Add all" and the cards bright, its **OK** usable once a device is in the profile (done by itself
           when every device is in: "Add all" gone); **the third, on the Pre-map button**, waits for the pre-map applied; then the tutorials go
           global (the hard stops of "Onboarding made strict"; the waiting third tip
           holds the rest back) (each where its feature is
           met). Each link is done by the app's state (a profile, its pre-map applied), never by a click: a dialog
           cancelled leaves it waiting. **"Pre-map applied"** = a device in the profile, nothing left to pre-map, and
           an action on one of its devices, **whatever it drives** (vJoy, keys, a macro; with vJoy only, a keys-only profile's tip would wait for good). No tip before first run is over, nor over a dialog, the doctor, a device's
           setup or its LED section.
        **As built**:
        - **The opening words**: the whole window before the loading screen (the scan goes on behind), the title with a
          sky blue line under it, each paragraph's lead sky blue and its text white, the thanks gray (the three
          main colors); the language picker (English (US) only, "More languages later"); the open tab sky blue and
          underlined; "Continue" saves `[gui] last_version_seen`. **About** in the footer, left of "?", opens the same
          card over the GUI.
          **Its size never follows its content**: the same size on both tabs, whatever the change
          log's length, the text scrolling inside; the size from the window's room, as every big overlay ("Big
          overlays take their size from the window").
        - **The doctor's yellow**: the devices' setup waits for vJoy installed and our exe on
          HidHide's whitelist (a check can wait for several others); its cards: "The doctor's two cards" below; the doctor comes back after the
          last device during first run.
        - **New devices bound on sight** (else a new
          user's sticks would have no card): while Off, a game controller matching no binding gets an ID and its card, named
          after itself; one that looks like a known device changed ("maybe") still waits for the user (`bind`).
        - **A card's quick add / remove**: a green ⊕ at the right of a card not in the profile, under its title line, just above "Optional", a red ⊖ on
          hover for one in it (the "···" menu keeps both).
        - **A profile with no device is red and blocks Switch on**:
          "This profile has no device". **Nothing
          pre-mapped stays orange, a plain warning, no question at Switch on** (an experienced user may map by
          hand on the fly): "Nothing on vJoy yet, so … drive nothing: use Pre-map" (the devices that light the Pre-map
          button), **only while the whole profile drives nothing on vJoy** (a device added beside
          others that drive vJoy, a DualSense kept for its lights or a mode switch, gets no warning; the Pre-map button
          still lights for it). **Any output counts, vJoy or otherwise**: a key, the mouse, a game through
          its add-on, an LED. No output at all: the warning. The footer says the next step instead of a count: "profile has no
          device yet: add one", "profile drives nothing yet: use Pre-map". Go / no-go's frame doesn't open by itself
          while a tip is up.
        - **The device's own LED edits need no profile**.
        **As built, the setups**:
        - **Two setups**: the card's cog menu has "Calibration…" and "Set up LEDs" (each only when the device has that
          part; "LEDs" = a Virpil, by its vendor ID: no list of models), grayed While On. Each yellow line on the card is a
          link to its setup (underlined on hover; While On a hint says "Off only"). The calibration window's title is
          "Calibrate axes", the LED canvas's "Set up LEDs"; neither opens the other. The card's green "Setup done"
          follows the part just finished.
        - **The doctor's two cards**, axes first: "Axes to calibrate: …" (Calibrate) on the Devices line and "LEDs to set
          up: …" (Set up) on the LEDs line, two checks (Devices set up, LEDs set up) waiting for the
          same two apps, each walking its devices ("· 1 of 3" in either window); the LEDs' card stays quiet while the
          devices are on their way.
          In a walk, **Apply** or **Skip** (the slides) goes on in the calibration, **Done** in the LED canvas;
          **Close** or Escape ends the walk, back to the doctor during first run, the devices left still listed.
        - **Hands off is 7 s** (counted from the first reading, as before); the capture is asked from the first slide
          on, so a slow device is open by then.
        - **No Switch on while a setup is open** (either window): the window tells the controller each frame, the
          controller refuses every Switch on (the window's button, the tray, a hotkey, `--on`) with an orange "Not
          switched on: a device's setup is open".
        - **"Ignore this device"**: a tick in the card's cog menu, Off only. Ticked only on a card not in the
          active profile (else its hint: remove it from the profile first); **unticked always**, in a profile or not
          (another profile may need it). `not_used = true` in `bindings.toml`. The card
          dims (its name and words faint), its yellow lines and setup entries go, the line reads "Ignored: {app}
          never reads this device". The doctor leaves it out of both cards; the finder and the LED thread
          never open it, **its LED baseline included** (a Virpil set up before, then ticked, stays dark); `run` drops it even from a profile that names it (a note in the session log). **No LED
          canvas for it**, so no LED picker (an LED action's, a light's, a mode's color) offers it (else a DualSense would show in every LED edit).
        - **"Remove this device…"** ([H26](EDGE_CASES.md#device-health)): the cog's last entry, forgetting a device for good. **Everything goes**: its calibration,
          name, color and its stacks in every profile (parked ones included), **one safety copy** kept in a `deleted\`
          folder (as LED presets). Its LED layout stays while another unit of the same model is known. **Plugged in, it
          waits** (removed while plugged, it would come straight back as a new card, as if nothing
          happened): the dialog says "It's plugged in: unplug it to delete it" in sky blue and Delete stays grayed until
          it's unplugged; the dialog follows the plug.
          **The warning**: a dialog listing exactly what goes ("3 profiles lose 41 stacks, its calibration…"),
          Delete in red, no name to type. **Other devices' stacks that use it** (an LED action lighting it, a
          condition or a merge reading it) **stay as they are**: for the
          profile it's a missing device, so they show as findings in the profile check; the dialog warns and
          points at them, the user fixes them (an LED action may light it and another device too: the user cleans up or
          re-points what lost its target). **Its captures and checkup baseline go too**, nothing kept under its
          serial. Off only, like Setup. **Done, a green toast**:
          "<name> removed", its safety copy's folder linked. **As built**: the copy is
          `deleted\<name> <date>\` holding every file it changes or deletes at its own place (`bindings.toml`,
          `checkup.toml`, `health.toml`, `profiles\…`, `captures\…`), each read back before anything changes; a write
          failing halfway puts every file back from it, then deletes the copy ("nothing changed"); if something can't
          be put back, the copy stays and the toast names its folder. Order: profiles and archives, bindings, baseline and health (the
          last checkup's timings of it too), captures last. A profile or archive that doesn't read refuses the removal
          (named in the dialog). Every profile's Ctrl+Z history is cleared (an older profile would bring it back). The
          presets and app signals naming it stay, named in the dialog. Delete works the plan out again: changed since the
          dialog opened, it's shown again with the new numbers.
        - **Go / no-go**: "This profile has no device" is red and a hard block (no "anyway"); nothing pre-mapped stays
          orange, no question. **A device the profile needs, marked "Not used"**:
          red when the profile
          requires it, orange when it's optional. **Its card stays dimmed** in that profile, its band saying "Needed for this profile:
          untick "Ignore this device" in its cog menu" in red (orange when optional: "Optional in this profile…")
          (shown lively, the card wouldn't say why the profile is red). **A Switch on with the profile's own orange warnings** says so in an orange
          notification ("On, with N warnings"): started in the tray, it opens the window behind the game like any
          serious notice (the doctor's findings already notified, the profile's didn't).
        **As built, the first run on a real setup**:
        - **HidHide red on a new user's start** (point 2, (6) above).
        - **"Looking for your devices…"** (else the doctor would be green for a few seconds between the whitelist and the
          devices, Continue offered): right after HidHide stops hiding them, **the whole doctor waits under a veil**
          (a gray line alone left Continue inviting a click): the title and its line centered, a ring
          with an arc going round (Hands off's ring, endless), nothing clickable, Escape included; the Devices line
          gray underneath (a dashed circle, never a green check). Until Windows' game controllers reach our list and are
          bound, 10 s at most from the first look that finds us whitelisted. **The veil never outlives that wait**
          (with nothing clickable a stuck veil traps the
          user): the doctor keeps looking while its last verdict still says the devices are on their way, and the
          window drops the veil by itself about 12 s after it first showed. No notification. While we're off the
          whitelist (and through those 10 s) the doctor looks again every 2 s, as while HidHide's window is open: the
          whitelist change itself changes none of its inputs. A quick whitelist can bring the devices before the next
          look: no veil then, nothing to wait for.
        - **No tip while the setup is red** (we never know where a user stops), nor while the devices are on
          their way.
        - The empty home says "No device found yet: plug one in. Still nothing? The doctor's line at the bottom says why."
        - A setup finding's **"Fixed" takes its toast away** (else a red one would stay after its fix).
   5. **"What happened"** after a crash or an Off diagnostic (the report
      dialog is the share's, [led-share.html](gui/led-share.html)):
      - **Three cases**: (1) **the app crashed** (a crash file not shown yet): at the next start the window opens
        (point 3); (2) **`run` went Off by itself** (vJoy failing, a helper crashing twice): once Off, the
        window opens with the cause; (3) **it didn't end normally but nothing crashed** (the session log has no end
        line and no crash file: the PC restarted, lost power, a blue screen): **a gray note on Last session, no
        window** (likely not ours; a window would be noise). Dropouts stay as built (an orange notification once Off).
      - **The block**: "What happened" at the top of the window, over the lines: **one short sentence per known cause,
        then what to try** ("vJoy stopped answering. Restart the PC if it happens again."; "A part of SideStick
        crashed twice. Your controls were released."). A cause we don't know: "Something went wrong inside
        SideStick. Sending us a report helps us fix it." The causes are read from the crash file and the session log
        (typed, never parsed from English: the engine's events).
      - **"Send a report…"**: **the share's module and dialog**:
        "This is all that goes:", the whole text in its scrolling box, "Copy", "Cancel",
        "Send by email" (a `mailto:` and the text on the clipboard). It carries the crash file and **the session log's
        last few minutes**, not the whole session (folders and the user name already hidden). One module for every
        report until the reporting design ("Testers and reporting") grows on it: its channels plug in there.
      - **"Got it"** closes the block; **Last session calms to a gray note** until the next session, "Send a report…"
        still on it (as the share's "you can still change your mind").
      - **"Open a GitHub issue"**:
        a third button in
        the same dialog opens a pre-filled `issues/new` page (a title and a short body: a link can't carry the file)
        with the text on the clipboard, to paste. **Never posted by the app**: that would need a token, never ours to
        hold or ship. A user with no access to the repo gets GitHub's own page: email stays the default.
        **As built**: the row reads "Open a GitHub issue · Send by email · Cancel", email
        the suggested one; the text to the clipboard first, then the form (`1-bug.yml`, or `2-led-share.yml` for an LED
        share) with its title, the version line and the kind (or the device) filled; its note in the email's place
        ("Our issue form is open in your browser…", or no browser opened: email instead).
      - **The details**: (1) **every clean end
        writes an end line** in the session log (Quit, closing the window, Windows ending the session, a second copy
        refused): without one, case 3 would fire every time; the doctor reads the log before this one.
        (2) **The causes are typed** (`RunStopped`); a crash
        file's cause is "Something went wrong" unless its thread names one. (3) **"Got it" is the crash's "seen" mark**; Switch on keeps its own, so it's never asked twice. (4) **No privacy
        filter beyond what's built**:
        the folders and the user name stay hidden, as today; serials, USB
        paths and the games' exe names go as they are. The GitHub link's body holds the
        version and the cause only, never the text (a URL ends up in logs). (5) **Sizes**: the log's last 10
        minutes, 300 lines at most; several crashes since the last start: one block for the newest, "and 2 more
        before it", the report carrying the newest. (6) Performance: nothing on the input path, two small reads of a log at
        start (its first line and its tail); budget unchanged.
      - **The typed causes, as built**: `StopCause` in
        `crates/core` (`notice.rs`): a helper crashed twice (which one), vJoy stopped answering, the window crashed too
        often, a window that won't open. `RunStopped` carries the cause, and the engine's English `detail` for the
        console, the log and a report: the notification words the cause (`notice.run_stopped.*`). The Off state's reason (`set_state(Off, why)`, shown as a detail under a translated line) is `run`'s
        error string; the "What happened" block carries the cause there. Every stop said while On
        writes a typed line beside its English in the session log, `stopped: <token>` (`vjoy_write`,
        `leds_twice`…): **a token is never renamed once released, only added to** (a test pins them); a token this
        version doesn't know reads as "Something went wrong", never an error (a log from a newer version).
        **The end line** is the same kind of typed line
        (`ended: <how>`), written by the app's last step, a window's give-up while Off included (it has no `run` to
        say its stop); a log written before the end line existed (its header without the end line's mark)
        is never read as case 3, or the first start after the update would say "didn't end normally" for nothing.
        **Its rules**: (1) its `how` is a
        stable token like a stop's (`quit`, `window_closed`, `session_end`, `second_copy`, `gave_up`), pinned by a
        test, never renamed; (2) written **and flushed** by the app's last step, Windows' session end within its
        4 s; (3) **a crash wins**: a crash file not seen and no end line is case 1 only, never also case 3; (4) **a
        stop comes back at the next start only if nothing showed it**: its log ends with `ended: gave_up` or has no
        end line. A stop seen Off in its own session, then a normal quit, isn't shown again.
        **A crash and a stop together** (a helper crashing twice leaves both crash files and a
        stop): the block shows **the stop's cause** ("A part of SideStick crashed twice…"), the crash files go in
        the report, and "Got it" marks them seen too: never a second block for them. Only a stop that is a crash
        (a helper twice, the window's crashes) lends its words: a vJoy stop beside an older crash file doesn't.
        **As built**: `crates/core` `last_session.rs`: the `ended:`
        tokens (`EndHow`, pinned), the header's `(ends logged)` mark, and the pure reader (`Log::read`: the first line
        and the tail's lines, the end line anywhere in it; `what_happened`: the cases above, table-tested). One end
        line per process, the first call wins (`session_log::ended`, written then synced): the dot's Quit, the
        window closed, Windows' session end **at once in the tray's handler** (before the switch off: the app may
        not get to its last step), a give-up. Two small reads at start, the log's first line and
        its tail. The window's give-up writes its own `stopped:` line in the app's last step, On or Off (the notifier
        leaves those two causes to it), so there's one per give-up. **In addition**: (a) two more tokens: `run_ended`, a terminal's `run` (Ctrl+C, `--seconds`, a closed console, a
        failure or a stop, each shown in its console), and `command_ended`, another command that opens a log
        (`doctor`), **skipped by the reader** like a second copy (not a session: it would hide the one before), the walk back
        **bounded to the last 10 logs** (twenty `doctor` runs must not mean twenty reads at start);
        without them, any CLI test before a window start reads as case 3; (b) the first window that can't open writes `gave_up` with no
        `stopped:` line ("Something went wrong"); (c) a second copy is a terminal's `run` refused while the window's
        engine runs (a second window launch opens no log); (d) **not handled, dev only**: a terminal's `run` still
        running while the window starts has no end line yet, so the window would say case 3; the reader could skip
        the log of a live engine (`one_engine`'s holder), if it ever bites.
      - **The block, as built**: the
        reader is wired (the app's `last_session.rs`: read once at start, this session's own log skipped, at most 10
        logs walked back, the tail's last 64 KB). The doctor's fact is typed: `Problem::LastSession { end, seen }` (core
        `setup.rs`; `end`: a crash with its cause and the older unseen crash files, a stop, ended badly), orange while
        its card asks for "Got it", a **gray note** once it's clicked or for a session that ended badly.
        **The sessions sit at the top of the window, never a line in the list** (no line repeating the block, no card nested in a line): "Last session" always, a title with its sign (a
        green check when it ended normally, no card), its card under it only when there's something to say (orange
        outline while it asks for "Got it", gray once a note); 20 px under the window's title. **A stop in this
        session** comes first, "This session", **red** (the notification is red too; the
        last session's are past, orange), and while it shows **the stethoscope is red and the window's title is its
        words** ("Switched off by itself", white), its card the cause's sentence only; "Got it" calms both.
        The card: the title, the cause's sentence (the notification's own words, `notice.run_stopped.*`, or
        "Something went wrong inside {app}. Sending us a report helps us fix it."), "And 2 more crashes before it.";
        its buttons: "Show in folder" (a crash), "Send a report…", "Got it". The window opens by itself for it once
        Off, never on first run. **Case 2 in its own session**: the window catches `RunStopped`, opens once Off; Switch
        on's red line words the cause too (`run`'s English stays in the log and the report); switching on again ends
        it, as soon as the Switch on begins (Starting or On: a Switch on that then fails says its own reason, not the
        old stop's; the stop's notice comes while the state still says On). **"Got it" is the seen mark**, shown at once. On this session's stop it marks every crash file
        so far seen, so a live stop's crash files (a helper twice) never come back at the next start; on the last
        session's block, only that block's crash file (and those before it): one this session left since still shows at
        the next start. **A stop dealt with** (switched on again, or "Got it" on its block)
        writes a `resumed` line after its `stopped:` line, so a power cut later in that session reads as case 3, not as
        the stop again (a log without it reads as before). **`doctor` or `run` beside a running app** doesn't walk back:
        the newest log is the app's own, still open, not a session ended badly. The walk back takes the logs by when
        they were last written (a clock change can put their names out of order). A helper crashing twice left two files: "crashed
        twice", never "and 1 more". "Send a report…" is a crash's report when there's a crash file, else a problem's.
        The block's lifecycle is pure and tested (`sidestick-gui` `what_happened.rs`). Its words: `setup.last_session.*` and `doctor.this_session` in `en.toml`. Performance: two small
        reads per log at start (the launch's "last session" probe, in its own thread), nothing on the input path;
        budget unchanged. **Left as built, to watch**: (a) a crash the app survived (the window's crash,
        a new one opened) leaves a crash file not seen: the next start opens the card too, after a normal quit, as
        the design says (a crash wins); the GPU crashes will show it. (b) Started On with a crash pending, the window
        waits for the first Switch off.
   **Calibration comes in with step 4, live health doesn't**:
   the ends and
   the rest band ("Device health" below) are measured by the device's calibration (step 4). New, designed in
   that step: **the calibrated rest band and ends shown in the curve editor and the zone display**, and **deadzones
   handled the same way whatever the vendor** (the device's own setting or ours). Drift, flicker, the wear history
   and the health report stay for later. **A stale calibration is live health's** (H11): data
   the calibration says can't happen (values inside an old jump once the vendor's deadzone is set to 0, a range that
   no longer fits) is caught there and a new calibration is proposed. Until then the old jump only reads as a wider
   rest band.

## GUI

**The style guide**:
[style.html](gui/style.html), every shared piece on one page with the theme's real values. A new idea (a
sketch, a picture from a website) names the piece it changes or adds; a new piece goes on that page and the pieces
around it are checked against it; a clash is settled one way, everywhere. Settled with it:
**6 px corners everywhere** (status rows too); **the suggested button drawn as if hovered**, never green;
**four named text sizes in the theme**, every part taking one: title 18, heading 15, body 12.5 (egui's), small 11 (from
the 15 sizes in the code); the signs in shape ("Levels"). **As built** (the style guide's pass): the four sizes are egui's text styles (title a named one), buttons and monospace at the body's size; the old sizes moved as the guide's table says (`look::TextSize::of_old`). Kept apart: the two big painted page titles at 24 (the device setup's "hands off", the doctor's "looking" veil), the drawn icons, the record button's plain red dot (not the red level's sign) and the device setup's "✓ done" glyph in the On green (not a level). **Text left-aligned everywhere**,
the doctor's
cards included; a long text that reads badly is shortened or split.

**Always dark, never following Windows**: our look in both of egui's themes, the dark one chosen (`theme::apply`).

**Failures in the user's words**. No sentence built in the app reaches the GUI: each
failure is typed, its words in `en.toml`, the technical reason (an OS error, a path) in the session log only. The CLI
keeps its English. Four families:
1. **Something to do** (a game running, a name empty or taken, a new device with no vJoy device or not fitting, vJoy's
   tools missing, an LED group changed since): each its own words, saying what to do ("Close Star Citizen first").
   **A name's problem shows under its field, the dialog left open** to fix and retry; the others a **yellow toast**.
   **A file changed on disk just before the edit** (a hand edit, the engine refreshing a fingerprint,
   the edit refused and the file read again) is one of them: "{profile} changed on disk: make your change again".
2. **Gone meanwhile** (a profile, preset, stack, device or group deleted just before the click: the view was stale):
   one sentence with the thing's name ("{thing} isn't there any more"), **a gray toast**, the view refreshed. The only gray
   toast: a click that did nothing, with nothing said, reads as a missed click ("Levels" says so).
3. **Not saved** (a write or a folder failing): **a red toast, staying until clicked** ("Couldn't save {profile}: your
   change isn't kept").
   No footer line beside it. **Every file the
   app saves**, not only a profile: `settings.toml`, the presets, `bindings.toml`, each in its own words ("Couldn't
   save your settings"). **One toast per file**, which counts as more fail ("Couldn't save {profile}: 4 changes
   not kept"), never a pile of them from a dead disk. A failed save
   **rolls back**: the file, home, the engine and Ctrl+Z keep the old version;
   an editor that sends as it goes (the macro editor's presets) takes the file's version back.
4. **The engine refusing an edit** (core's typed errors: stacks, modes, merges, presets, layouts): **prevented
   rather than explained**: the GUI grays the action out with a hint saying why, so a refusal can't happen; one that
   still slips through gets one generic sentence ("Edit not made: {what}"), **an orange toast with "Details"** (one that slips through is our bug, its log lines matter for a report).
**Home's orange line is retired for failures**: a failure
shows where it happened (the field, the dialog) or as a toast.
**"Details"** (rather than a log viewer): a red or orange toast, and its line in the notifications
column, has a small "Details" link that unfolds the session log's lines behind that one failure (small monospace text,
marked as technical: the log's English, shown as data, not translated, like the CLI), with "Open the log", which shows
the session log in Explorer. A full log viewer in the window: not now (IDEAS.md).

**Who speaks**: **"we" is the team, the app is its name** ({app} in
`en.toml`). "We" only where people behind the app speak (the LED share: "Would you help us add it?", the library, the
reports); what the program does or can't do takes its name ("SideStick can't tell them apart", "Show SideStick where
your LEDs are"). The product's name is `{app}`: one line to change.

**A state not known yet is gray until it is**: a card or a line waiting for an
answer (a vJoy change running, devices on their way) is gray and its row spins, never red with a Fix: it gives the task a rhythm
and draws the user's attention more. The report may keep it red underneath (what holds Switch on back).

**Until a card has its button, its sentence says what to do**: a
card whose helper isn't built yet never leaves the user with nothing to do. The words: [doctor-messages.html](gui/doctor-messages.html). **As built** (`Problem::VjoyHeld` carries `used`, and a fixed notice finds its line with
`sidestick_doctor::group_of`):
- **vJoy disabled**: a button, **"Turn vJoy on"** (the missing helpers' planning
  pass; the fork's `vJoyConfig enable on`, read in its source). Built (below, "Turn vJoy on", as built): when the
  command fails, the card adds "tick Enable vJoy in vJoy's configuration tool" to its sentence.
- **HidHide isn't running**, detail: "It's installed but its driver isn't loaded. Restart Windows; if it's still not running,
  reinstall HidHide."
- **vJoy held, used by this profile** (red): kept. **Its holder unknown**, detail: "Close the other program that feeds
  vJoy (Joystick Gremlin, a game's own tool…) to use this profile."
- **vJoy held, not used by this profile**: **yellow**,
  detail: "This profile doesn't use it, but two programs feeding vJoy at once can
  clash. Better close it."
- **A device missing**: its button is **"Make it optional…"** (a button is an
  action; "…" because it takes you to the tick on the device's card).
- **Unknown LEDs**: title "{product}: unknown LEDs"; detail "{app} doesn't know this
  maker's LEDs yet. If your {product} has some, would you help us add them in a future update?"
- **A finding fixed**: the notice's title is the group and "fixed" ("vJoy: fixed"), its detail the finding's old title
  struck through, not "Fixed: vJoy isn't installed". The groups' OK words stay in the doctor's rows: they'd be wrong
  while the group has another finding.
- Identical devices, a new device and the checkup: below.

**The missing helpers' planning pass**:
- **No "Show which program holds vJoy"**:
  vJoy gives the holder's process, so the title names it. The name's lookup is sturdy (Windows'
  process list names a program run as administrator too); with no process from vJoy, the sentence above.
- **"Open the guide"**:
  the guide ships in the release zip, a section per check (its anchor the check's ID), opened in
  the browser at the card's check; the French draft beside it, opened in the app's language.
  **How it's made**: **a small documentation site built
  with MkDocs and its Material theme** (MIT), the structure of JG-Ex's site, familiar to gamers (the
  structure counts, not that page's look): a sidebar, sections, a search. Its look: the theme's own, our accent color
  at most. Sources in Markdown in the repo (`docs/guide/`, readable on GitHub too), built locally by the release
  script, its **offline** plugin so the `guide\` folder in the zip opens from files.
  **The tool: Zensical**, Material for MkDocs' successor by its
  authors (MIT), the same Markdown and `mkdocs.yml`: Material is in its last maintenance period and MkDocs 2.0 drops
  the plugins. **As built**: `python tools/guide/build.py` (Python 3.11+,
  `tools/guide/requirements.txt`) gathers `docs/guide` (and `docs/RECIPES.md` as `recipes.md` once it's rewritten) into `target/guide`,
  builds there (Zensical builds only inside its folder) into `target/guide/site`, then makes it **local only**: the
  system's fonts (no Google fonts), the search's helper shipped in the site (`tools/guide/vendor/`, iframe-worker,
  MIT), and the build fails if a page still loads anything from the web (the guide opens offline; nothing leaves the
  PC).
  - **Two sections**: the guide (the order of the setup, the apps, then the setup, then play: before you start
    (unzip, SmartScreen, Smart App Control and its cost), vJoy, HidHide, devices, LEDs, administrator, last
    session, the checkup, sending a report, removing everything) and **the recipes** (RECIPES.md, "how do I…?").
  - **One anchor per doctor check** (`#vjoy-installed`, `#whitelisted`…, from `crates/doctor/src/check.rs`); **a test
    fails when a check has no section**, as RECIPES.md's snippets are parsed: no check ships unexplained.
  - **Its outline**: the pages in onboarding order, a
    real walk-through for the first profile, four drawings (SmartScreen, the whitelist, hiding a device, vJoy's
    "Enable vJoy"), check anchors in kebab case.
  - **On the web** (Pages needs a public repo): built locally, pushed to `gh-pages`, no
    Actions minutes.
  - **The app's links, as built**: each doctor card's **"Open the guide"** at its check's
    section (`Check::guide`: page and anchor; the test reads `docs/guide`), and **"The guide"** beside Continue on the
    opening words and beside Close in About, at the guide's home. **"?" stays the tutorials**.
    Both show only with the guide beside the exe (the zip's
    `guide\`; a dev build finds `target\guide\site`). **Windows drops a `file://` link's `#anchor`** (tried:
    the page opened at its top), so the app writes a small redirect page to the temp folder (`SideStick-guide.html`)
    carrying the whole link and opens that; a notice "The guide didn't open" when the browser can't.
- **"Set it up" for a new device is no helper of its own**: a new device is bound on sight with its card, and
  the setup findings ask "Axes to calibrate" and "LEDs to set up" (point 9, step 4; their toasts). **The one thing
  added: the walk ends on the new device's card**, its ⊕ lit, so adding it to the profile is one click (never added
  by itself: the user decides). **As built**: outside first run (it goes back to the doctor, to
  Continue) and with a profile, the first walked device not in it gets a green ring on its ⊕ for 4 s, scrolled into
  view; a walk closed early ends there too. **A new device has no note**
  ("\"X\" plugged in"): it speaks only through its setup
  findings.
  Another model replacing an old one (use case 1's "it replaces…", a rebind): a task of
  its own.
- **The checkup is the deep probes** (it measures, it doesn't check everything): calibration and LED setup are the setup
  findings' and the card's cog menu already. What only it does, too slow for the light check: **DirectInput's timing and a vJoy write and
  read-back** (with the user's OK: it moves outputs); each device's report rate and whether it signals its data (D14)
  are the calibration's to measure (the split below).
  On demand from its row's "Run", Off only, a little over budget accepted while it runs (as point 9). Its findings
  in the user's words ("your stick reports at 60 Hz: try another USB port"; 125 Hz itself is fine); the report reuses its results
  (Diagnostics bundle). **It also records each unit's baselines**:
  report rate, timing, noise at rest, kept with the unit as its calibration is
  ("A device swapped for another unit"), for live health to compare with later (H8, H11). Where and how they're
  stored: below. **Named in the code**: `Group::Checkup`, `Check::Checkup`, `Problem::CheckupNotRun`,
  `settings.toml [doctor] checkup` (its old key `full_check` still reads; both at once don't, so a write of `checkup` drops the old one).
  **Split with the calibration**: a report rate needs the device moving and noise at rest needs hands
  off, which **the calibration's capture already does**. So **the calibration measures each unit** (report rate, whether it
  signals, noise at rest) and its measure becomes the unit's baseline when the calibration is saved, from day one
  (onboarding calibrates every device); **the checkup**: DirectInput's timing, each device's open and poll, **3 s hands
  off by itself** comparing each device's noise at rest with its calibration's, vJoy's write and read-back. A device with buttons only gets no rate (it couldn't anyway); a baseline refreshes when the
  device is calibrated again. **The calibration's first slide says so**:
  "its health baseline, so {app} can tell you later if it starts to wear
  out".
  **As built**:
  - **The measure** (`sidestick_doctor::checkup`, pure, tested): while a device's setup captures it, the finder reads it every
    half millisecond (the calibration keeps its own readings every 4 ms; 1 ms steps read only about
    650 times a second) into a `Recorder`. **Noise at rest**: half the
    whole spread of the hands-off readings, their spikes left out by the watch's own definition ("Live health" point 11: the calibration's own measure); an axis touched meanwhile isn't measured. **Report rate**: the most changes seen in any
    250 ms of the moves, per second, as the common rate it most likely is (125, 250, 500, 1000 Hz…): a poll never sees more
    changes than the device sends. **"At least"**: a rate within 90 % of the reads' own is what they could see, the device
    maybe faster ("at least 650 Hz", never a slow finding). **Signals** (D14): the share of its changes read with its event set (25 % or more:
    it signals). The first 300 ms after a device opens are dropped (D10). Handed over once the capture reaches its results
    (a capture left halfway measures nothing), kept as the baseline when its calibration is saved.
  - **Where** (`%APPDATA%\SideStick\checkup.toml`, format 1; a file of its own, so neither rewrites the bindings): the last
    checkup's results and one baseline per unit, keyed as its calibration (`Bindings::unit_of`: vendor ID and serial),
    else by place. A baseline: from the calibration (when, rate, signals, noise per axis), from the checkup (when, open,
    poll). A new calibration replaces its part whole; nothing listed, nothing forgotten. **Unreadable for now** (locked, no rights:
    not missing, not garbled): nothing is written over it until it reads again (it would wipe every other baseline);
    garbled: kept aside as `checkup.toml.bad`. Each change reads the file again and writes it under one lock. `Baseline::compare` (rate halved,
    stopped signaling, twice as noisy): the checkup's hands off uses the noise; live health will use the rest.
  - **The dialog**: the Checkup row's "Run" opens it over the doctor: what it does, "Run the checkup" (then "Run it
    again"). **vJoy is always tested, no tick** (the dialog says it is); **while a linked game runs,
    Run grays** and the dialog says "Close {game} first: the checkup moves vJoy's outputs for a moment." (as Turn vJoy on; the programs looked at only while the dialog shows). Running: **the calibration's hands-off page**, its
    ring emptying over 3 s ("Hands off your devices"), then a spinner for vJoy; then the last results: the Checkup line's findings first (each its title and what to do, in its level's outline: the line
    opens no cards of its own), then Windows' device list, each vJoy device, each device's numbers from its calibration
    and its noise now ("1000 Hz · noise at rest ±0.05 % · now ±0.06 %", yellow twice as noisy), each line with its level's sign, **gray for "not measured yet: calibrate it"** (a state not known yet is gray). The
    style guide's Dialog, Buttons, Notice (the findings), Waiting and the signs in shape; nothing new. Off only, one at a
    time; refused while a vJoy change runs; its vJoy test skipped in pretend mode (vJoy never touched there). Its end writes `checkup = "done"` (a first run's Continue doesn't
    put a checkup done back to "later").
  - **The vJoy test**: each configured vJoy device another program doesn't hold, its first axis written to 0.6 then -0.6
    through `VJoyOutput` (the fail-safe covers a panic), each read back through DirectInput as a game would (500 ms at
    most); then every axis of it put back where DirectInput read it before (its rest set to those, then the device let
    go); held: skipped. **It passes on movement** (asking for the exact values, a tester's vJoy 2 that worked in games came out orange): the
    value read moves by over half the step from where it was, **either way** (a
    half-range calibration in `joy.cpl` turned a vJoy 2 round: -0.42 at rest, +0.60 written, -1.00 read); within 2 % of each value written it passes, off them it's
    **rescaled**: a calibration in Windows, which we never touch ([H5](EDGE_CASES.md#device-health)'s rule). **Orange,
    hard**: its line
    "vJoy {n} has a calibration in Windows: games get it rescaled" and a finding whose card says how to remove it
    (`joy.cpl`, each "vJoy Device", Properties, Settings, "Reset to default") **on every vJoy device**.
    Not passed or rescaled, the values each vJoy reader read before and after each target go in
    the checkup's file, the session log and the report.
  - **Findings** (on the Checkup line, whether the checkup ran or not):
    **yellow** "{device} reports only {hz} times a second" below 125 Hz (try another USB port; 125 itself is the USB default many sticks use and flight hardware is expensive); **a note** "{device}
    doesn't tell Windows when it moves" (D14: read every millisecond instead); **orange** "vJoy {n} doesn't pass values on";
    **a note** "Windows takes {s} s to list your devices" past 1 s; **yellow** "{device}: {axis} shakes {times}× more at rest
    than at its calibration" (twice or more, and past the calibration's own "noisy" mark, ±0.5 % of the travel:
    below it, even a doubled noise is negligible; its detail says first that an axis without a hard center or with
    soft springs settles differently each time; the hands off against the baseline; a calibration newer than the checkup is the
    new reference: nothing said until the next checkup). Pretend faults: `slow_reports`, `not_signaling`,
    `vjoy_no_read_back`, `slow_list`, `noisier`.
  - **The report** carries "The last checkup" (its results and each device's baseline, in English); `sidestick checkup
    [--vjoy]` runs it from the command line.
- **"Send a report…" in the doctor** (the dialog is the share module's, as built):
  1. **A report is global**: one button at the foot of the doctor's window, not on each card; the crash's
     card keeps its own; the header's "Report a problem" opens the same dialog.
  2. **What it carries**: the version, the doctor's findings as they are now, the last checkup's results and
     baselines (once it has run), the session log's last 10 minutes, the newest crash if any, and one optional
     box, "What happened? (any language)". All shown in the box before it goes.
  3. **Text, not a zip**: the tester sees all that
     goes, it pastes into a mail or an issue, one module for every report; and a zip may be caught by mail
     filters. What only a zip could hold (profiles, bindings) comes back later as a tick, "Add my
     profiles".
  4. **Later**: the recipe match ("This might
     be it") and the channel remembered.
  **As built**: the foot's button bottom right, a beetle icon (not a second "Send a report…" beside the crash card's); the crash's card "Send a report…"; "Report" the beetle in
  the title bar ("Our own title bar"), Off and On, on both views. The snapshot is gathered when the dialog opens (the controller's
  `report.rs`), in the report's English (the CLI doctor's words): the version and time, **a line with Windows' version and
  build and vJoy's version** (useful for triage, nothing private; Windows from the registry, vJoy from
  the doctor's last light check), the doctor now, "The last checkup" (its results and each device's baseline), the
  session log's last 10 minutes (its heading line always, at most 400 lines). **From the crash's card**: the crash the card
  is about, and the session log it happened in, found by the crash's time (not by age: a Switch on after the relaunch
  would send the wrong log), its last 10 minutes up to the crash, unless this log shows them already.
  **Else**, when this log is younger than 10 minutes (a launch after a crash or a Switch on), the log before it too, its
  own last 10 minutes. Then the newest crash (its crash file, which has the stack, else `crashes.log`'s newest entry), whether it was
  resolved or not. The user's words go on top as typed, not through the privacy pass (theirs, and shown). **The privacy
  pass** runs once over the whole snapshot, whatever file it came from: the user's folders and name, and in the report
  only the PC's name (`%COMPUTERNAME%`, a word; the logs keep it), our exe's folder (`<exe folder>`) and the profile
  folder's 8.3 form (`C:\Users\ANNSMI~1`, as `%TEMP%` often holds it: `%USERPROFILE%`). The
  subject: `[SideStick report] problem: <the user's first line, 60 characters>` (the doctor's summary when empty),
  `crash: …` from the crash's card (its error's first line, 60 characters, when empty: it rides in the `mailto:` link).
- **"Turn vJoy on"**: a button on the red "vJoy disabled" card, through our vJoy
  control (`vJoyConfig enable on`, the fork has it; the same admin prompt as the pre-map's changes). **Guarded as
  any vJoy change** (it restarts the driver): Off only, refused while a linked game runs, Switch on waits ("vJoy is
  being changed"). Fixed is fixed: the doctor checks again after it, the card goes or says the command failed and
  keeps its sentence (above, "Until a card has its button"). **Tested with Joystick
  Gremlin closed** (it touches vJoy).
  **As built**: `Helper::TurnVjoyOn`, first on the card, the guide after it. `vjoy_config::Tools::enable`
  runs `vJoyConfig.exe enable on` alone as admin (no `cmd`: one call), then reads vJoy's DLL until it answers enabled
  (20 s at most: the tool says nothing either way). The doctor's own job slot in the controller (its end goes to the
  card, not the pre-map); one vJoy change at a time, the pre-map's included. While it runs the button grays as
  "Turning vJoy on…" (a second click would be a second prompt); the doctor shows "vJoy is being changed" meanwhile,
  **drawn gray** for any vJoy change, its row spinning with no Fix badge (a wait, not a fix;
  its level stays red in the report, which holds Switch on back). **A linked game running grays the button before any click**, the card saying "Close
  {game} first: turning vJoy on restarts its driver." (no click to be refused for a reason we
  know; the programs looked at only while vJoy is disabled: once a second then, the doctor's window open or not, a
  few milliseconds, off the input path). Still off after it: the card keeps its sentence and adds why ("Windows' admin prompt was
  declined: nothing changed.", the button kept to try again; or "That didn't turn it on: tick "Enable vJoy" in vJoy's
  configuration tool.", **the button gone**: it would contradict the sentence), the reason in
  the session log. The card's sentence with the button: "Its driver is
  installed but off: nothing reaches games until it's on." No backup of vJoy's setup first: it can't be read while
  vJoy is off, and enabling leaves the devices as they are (a device under vJoy's old value name only: [V6](EDGE_CASES.md#vjoy)).
  Pretend mode: the first click of a launch is as if the prompt was declined, the next fixes `vjoy_disabled`;
  `SIDESTICK_TURN_ON_FAILS` set, it fails.
- **Identical devices: two problems, two tools** (twins of a brand we don't drive have only the first):
  1. **Which twin is which, for the profile** (every brand, LEDs or not; what makes the card red when one drives a
     required device): **"Tell them apart"** opens a window in the live output's look, the twins side by side; the
     user moves one, its column lights up, the user names it ("Left", "Right"). Inputs only, so any device. The
     live output's look rather than the calibration's: both twins on one screen to compare (the calibration is
     one device's). **The design** (sketch [tell-them-apart.html](gui/tell-them-apart.html)):
     (a) **what's named is the binding's label**, nothing new: twins already bound, each card's dropdown lists the
     twins' labels, and with two the other card takes the other one, so the profile's mappings follow the right
     hand; new twins, a name field; (b) **remembered by the USB port** (D1): one twin moved to another port asks again;
     both cables swapped can't be noticed (a hint from each unit's rest center: IDEAS.md, too fragile for now), so the
     fix is **easy to run again**; (c) **opens from** the twins card's button, the device's cog menu ("Tell them
     apart…") and the new-device setup when twins arrive, never forced; three or more, each named in turn; (d) **its
     look**: the live output's device cards side by side, each in a color of its own from the start (the twins' own
     colors, a named card taking its label's), the one moving glowing in it; the window's outline **gray, as the
     other panels**.
     **To try it without twins**: a dev-only fault for the pretend switch, `-Fake twins`, on an APPDATA copy only:
     a LEFT MT-50CM3 and a RIGHT WarBRD listed as twins (same USB IDs and name, no serial, their controls
     masked to the counts they share), their real ports and inputs kept.
     **Its limits** (EDGE_CASES D19 to D21): **Off only**, grayed while On as the
     calibration; **the dropdown only when the twins' labels all differ**, else a name field per card (twins bound on
     sight share the device's name); **no Ctrl+Z**, running it again is the fix,
     made easy to do.
     **The engine's side, as built**: `sidestick_core::tell_apart`. A
     card is a piece of **hardware** (a twin plugged in, known by the binding reading it), a label a **role** (a twin
     binding); picks permute roles over hardware, and Done applies the permutation once: each role takes its hardware's
     fingerprint and calibration (`bindings.toml`), then the baseline, the last checkup's numbers and health under `Place`
     (`permute_places`, one permutation, never swaps in a row). A twin on a new port (D1, not bound) gets a card paired
     with the first twin not plugged in, as confirming its "maybe" would (its calibration staying on the place); both
     moved, no guess ([D24](EDGE_CASES.md#device-identity)): the naming is the answer, each role
     keeps its own calibration, baseline and health, only the new ports written. Done is refused when a
     twin was rebound or unbound since the window opened (nothing written). The name field case: names must differ
     (case aside), Done waits; prefilled isn't said, the user confirms each.
  2. **Which LED interface is which twin's** (known LED brands only: their LEDs are an interface of their own):
     the USB parent pairs them, no question ("Paired without asking first"); only when that fails, **the blink
     step follows in the same flow**: one blinks, the user presses a button on it.
  **The card's words**: "No LED control until then" only for a known LED brand, and only while the USB parent hasn't
  paired them all. **On the card**: no hub tip (the button is
  the fix), the detail "{app} can't tell which one is which yet." and **Tell them apart…** on the card (on the first twin
  bound; none bound: no button). **The card goes once they're told apart** ([D22](EDGE_CASES.md#device-identity)):
  every twin plugged in bound and their labels all different (case aside); twins bound on sight (one label) or one on a
  new port keep it.
  **A warning on each twin's card**:
  "Identical twin: tell them apart" in its bottom band, at the doctor's
  level (orange, red when one drives a required device), above the setup lines; a click opens the window (Off only,
  the setup's hover while On). It follows the doctor's twins finding, so it goes when the card does (D22).
  **The cog entry stays** for every twin, a conflict seen or not (the warning is gone once they're
  named, and swapped cables or a wrong pick need a way back, D21); the window's foot says where to find it again, as
  does the user guide (`guide/devices.md`, "Devices told apart").
  **The window, as built** (sketch tell-them-apart.html): its ways in are the twins card's button, a
  twin's cog ("Tell them apart…", grayed while On with the setup's hover, D19) and, for new twins, the same card, which
  comes with the setup findings as they arrive ([D23](EDGE_CASES.md#device-identity): no prompt of its own). A card's dropdown or field is grayed until that card moved (the user names the one they moved);
  the field takes the focus when its card moves, Enter confirms a prefilled name; a name taken says "Taken" and Done
  waits. Switching on closes it (nothing written). Done writes `bindings.toml`, then `checkup.toml` and `health.toml`
  (a failure: the session log and an orange notice, "{file} not updated"); the finder reopens each device where it
  is now. While it's open the finder also reads a twin on a new port, under its card's ID.

**No selectable text**: no label's text can be selected anywhere in the app (a clickable text is a button: no text cursor over it);
text fields still take a selection. Set once in the theme.

**A scroll bar never sits on what scrolls**: it has 14 px of its own, only while there's one. Set once in the
theme (`SCROLL_LANE`), so every list, menu and text has it; the few lists whose rows already end short of the bar keep their own room, never both.

**Big overlays take their size from the window** (else an editor is cut off in a narrow one): every big floating panel (the editors, the
doctor, the big dialogs) is sized by one shared rule from the room the GUI has, as the doctor's window is (70 % of
the width, the height less the bars), never a fixed width; its content scrolls or wraps inside it. **Never smaller than
the key editor needs** (its virtual keyboard), the zone editor included.

**Levels**: **one ladder, from bad to good**, for every finding and every event in the app
(the doctor, go / no-go, device health, the stacks, notifications). **Procedural**: each level's behavior sits in
one table in core, each level's color, shape and word in one place in the theme; a finding or an event only
carries its level, no part decides on its own (so a new kind, LEDs or macros, picks a level and gets the rest):

| Level | Means | Shape | Switch on | Notification | In the list |
|---|---|---|---|---|---|
| **Red** | What's set up **won't happen** | ⓧ | refused; "anyway" when the rest works | a toast, stays until clicked | always; never dismissed |
| **Orange** | It works, but **something changed or is off** (a device, the system, a file) | ⚠ | go | a toast (a settings.toml that doesn't read, said at the launch: stays until clicked, an easy one to miss) | dismissable |
| **Yellow** | It works as set, but **probably not what was meant**: "you can fix this" | ➜ | go | a toast, when it appears | dismissable |
| **Blue** (info) | **No problem**: a profile switched, a game in front, devices ready | ● | go | **none: the session log only** (95 of 97 in a first flight were blue; a kind's sound still plays) | not listed |
| **Gray** (note) | Information, nothing to do | ⓘ | go | no (a toast only for a stale view, "Failures in the user's words" family 2) | under "N notes" |
| **Green** (good) | Works, is back, got fixed, or running now | ✓ | | a toast, when it's a change (fixed, back) | not listed (for now) |

- **The signs in shape** ([style.html](gui/style.html) 2b): each level's sign is a filled shape in its color with a dark mark inside
  (`#1f1e1c`, readable on all six colors), painted as shapes, not font glyphs: red a circle with ✕, orange **a
  triangle** with !, yellow a circle with ➜, blue a circle with a dot, gray a circle with i, green a circle with ✓.
  The shapes in the table above are their marks. Still never a color alone. **The sign beside its text, not inside
  it**: a painted shape can't sit in a line of text, so every place
  draws the sign, then the text; a wrapped title keeps its sign on the first line, and a sign typed in words
  ("● Record", the gray sign before a name) is the painted sign beside the word. The footer's, smaller
  than the rule: **14 px** (17 by the rule).
- **The worst wins** where one level shows for many (the footer, a device card, the bell): red, orange, yellow,
  blue, gray, green in that order.
- **A change is a notification, on both sides**: something appears or gets worse, a notification at its level;
  something gets fixed or comes back, a green one. Something only calms down (orange → gray): its card updates,
  no notification (doctor, "A change is a notification"). Only events reach the bell: a setup notification's home is
  the doctor, a health one's the device's stethoscope (doctor, "Every toast has a home").
- **A sound is the kind's, not the level's**: your controls changing pings you in
  game whatever the color: a device lost (orange) or back (green), a profile switched (blue), a red flag
  (Notifications, the default routes).

- **The rule for picking one**: if it breaks something and warrants a no-go, it's red (a missing preset, a broken
  condition, a required device offline). Colors picked on the fly while building are reviewed against this ladder.
- **Never color alone** (color-blind players: yellow, orange and red are hard to tell apart for about 1 man in
  12): each level carries its sign (the painted shapes of "The signs in shape" above; yellow an arrow) and, in the list, a short word. Red is a circle with an x (a bare ✕ doesn't read as an icon; ✕ stays the close mark); the sign drawn 1.35 times its text's size, to read at a glance. In the code: `look.rs` (the drawing, the sizes), `theme::Signed` (a sign beside its text), `theme::sign` (alone).
- **Not levels**: sky blue is help (tutorials, hints), the editors' blue is zones and curves; the blue level is a
  deeper blue, clearly apart from both. **Yellow is only a level**: the split handles, the curve's center point and the yellow confirmations (Delete merge) get other
  colors. **A question takes the level of its worst consequence** (consistent with
  the rules used elsewhere): **red** when something will stop working ("2 conditions will break"), **orange** when
  something changes elsewhere, **no level** (neutral) for a plain "are you sure?". So no confirmation is ever yellow.
- **The footer** (a clean break between setup and profile): **"ⓧ setup broken: needs a
  fix · ✓ profile OK"** (the setup's words: "setup OK", "setup needs your
  attention", "setup broken: needs a fix"; a click opens the doctor), each part with its worst problem's level: setup is the doctor's (vJoy, HidHide, devices),
  profile the profile's own findings (presets, conditions, "driven by"). A click on the profile part opens its list.
- **The profile's list is the go / no-go frame**:
  it lists the profile's problems, each a link to the place to fix it; **the setup's are never
  there**: the doctor has the
  authority there, and a Switch on they refuse asks in the "Switch on anyway?" dialog with "Open the doctor". While Off it opens by itself when
  Switch on can't (fully) work; while On only from the footer, never by itself mid-game. It floats: it starts under
  the switch and is dragged out of the way. **"Dismiss all"** hides the orange, yellow and blue ones until one gets
  worse or a new one appears ("a change is a notification"); red ones stay.
- **The profile is checked again after each edit, Off and On alike** (On is live
  editing, "Views and navigation" point 4).
- **On after "Switch on anyway"**, or with a problem since: never green, **"ⓧ On · 2 problems"** in the worst one's
  color, the switch's own outline in it (no ring around it), until they're fixed.
- **In code**: one `Level` enum in core, ordered (the worst is the highest), carried by every finding and event;
  its behavior (blocks Switch on, dismissable, notifies, sound, counts in "Things to fix", the doctor's badge) are methods on it, its
  color, shape and word one function in the theme; no part picks a raw color. The doctor's own severity, the
  notifications' tones and go / no-go's verdict colors become it.

**What can be clicked shows it**: a value with a picker
shows a "▾" ("vJoy 1 Y ▾"), with a dim frame and the hand on hover; a card with a menu shows a faint "···" on
hover, whose click opens the same menu as its right click. **Tutorials explain concepts** (yellow means "you can fix
this", inherited stacks, which curve wins), **not where to click**: fewer of them, less overwhelming.

**Cards** (from the live output window; sketch [cards-device-view.html](gui/cards-device-view.html)): a block the user reads as one thing sits on a slightly lighter background with a light outline, the
blocks well apart. In the device view: **each input of the list, each output of the stack and the left column's
devices are cards** (as on home); the selected input is its card's outline in the device's color. **Built**: the inputs, the
stack's outputs and zones (a zone's own stack flat inside its card) and the devices as cards; the columns lost their
frame, the device's color line on top kept (2 points).

**Our own title bar**, the only layout. No Windows frame. **A thin strip of its own on top**,
above the header, which keeps its lines (the profile, the switch,
the on-air button; Modes and Games).
- **The strip**: the app's name on the left. On the right, plain icons **the sun** (the brightness, only when a device can follow, ["Brightness"](#brightness-one-level-for-the-cockpit)), **the cog** and **"?"**, a soft pill
  **"Report"** with the bug's icon and word in sky blue (reports are about more than bugs), **the version** in plain
  text, **a blue pill "Update to x.y.z"** only when one is found (["Settings"](#settings-in-the-cogs-overlay-or-where-theyre-used), Updates), then minimize, maximize and close,
  **smaller than Windows' own**, close turning red on hover. SolidCraft's feedback icon is left out (Report covers
  it). There is **no "to tray" button**: the close's question offers "Go to the tray" already.
- **What it opens**: the cog opens the big overlay on Settings, "?" on Tutorials, Report the report dialog, **the version What's new** (the opening words' About on its What's new tab). The window's footer keeps only the language (for now) and the bell; the doctor's footer only its bug.
- **The big overlay**: one dialog using the window, the same margin on every side; the pre-map's dialog as the
  reference (its frame, title, faint line and sky blue parts). **Three tabs**: **Settings** (the cog, F2),
  **App signals** (F3) and **Tutorials** ("?", F1); a click on the other icon switches tabs; **a click on the shade
  beside it closes it** (nothing in it waits to be saved). F-keys, as Ctrl+, is too near the zoom's
  Ctrl+ and Ctrl-; none while a field or a key capture has the keyboard.
  - **Settings** (below, "Settings"): categories as the pre-map's cards, their names in sky blue. **Startup** first
    (the three choices), **Your setup** (Back up everything, Restore…), **Add-ons** (a list of each one SideStick runs, with its version, its change log and Remove; Add and Update; "Add from a zip…", the add-ons folder: IDEAS.md "The add-ons list in Settings") and **Drawing** (the graphics card, the card through DX12 or the processor; the GPU priority
    following the focus; from the next launch).
  - **App signals**: their editor itself, centered in the tab, its changes applied as they're made; Cancel puts every
    signal back as it was when the tab opened. **Hold inputs' key combination** sits on the Inputs held row, beside
    the signal it drives: "Change…" records the next one pressed
    with Ctrl or Alt. The tab gets its own redesign later.
  - **Tutorials**: the groups in three balanced columns, the unseen dot in a fixed column of its
    own, the open tip's card in place of its row; "Show me in context" closes the overlay; "Reset all tutorials"
    under the line on the right, its hint first.
- **Under a dialog**: the strip is drawn above a dialog's shade, so dragging and the window
  buttons still work while a question is open; the cog, "?", Report and the version wait for the dialog (not for the
  overlay's own: they switch its tab).
- **Moving and resizing**: the empty parts of the strip drag the window (Windows' own move, so dragging to a screen
  edge still snaps); a double-click maximizes; the window resizes from its edges. **Moving draws nothing** (from
  SolidCraft): the picture catches up when the drag ends. Resizing shakes the inside a little, as with Windows' frame
  (EDGE_CASES W1). What goes: Windows 11's snap layouts on the maximize button and the Alt + Space menu.
- **How**: the plain egui way, not SolidCraft's window procedure: `with_decorations(false)` and viewport commands
  (drag, resize, minimize, maximize, close); a press Windows takes for a move or resize is let go before egui sees
  it. **The reference**: SolidCraft's own bar (MIT / Apache-2.0, credited in the README's "Thanks").
- **The live output window has the same bar**: the app's name, then maximize and close; **no minimize** (the window has no taskbar button to come back from) and none of the main window's cog, "?", Report or version. Dragging, the double-click and the edges work as on the main window; while either window is dragged, neither draws (one frame paints both). Its press handed to Windows is let go through an egui plugin (eframe's input hook sees the main window only).

**The suggested choice**: in a question with several choices, the one we suggest is
highlighted, drawn as if hovered for now (`theme::suggested`). First on "Add to profile"'s bring-back question:
**Bring back** (it also fixes the conditions its zones' removal broke). Other questions get one as we meet them,
only where one choice is clearly the better default.

**Dialogs and the keys**:
- **One dialog kind** for every question and form (New profile, the deletes, merge, split, pre-map, games, quit…):
  centered, not draggable, the app's colored outline; an open dropdown takes the first Escape. **Kept flexible**: dragging and the frame are one switch in the shared helper.
- **The buttons' order, the Windows way**: the main button first, **Cancel always last, on the right**, in every
  question, the delete questions included; one shared helper draws the row. The editors' Done and Cancel too.
- **A click beside a window** never closes one holding a form (an editor, the zone panel too, the merge, split and pre-map dialogs,
  for consistency);
  a plain yes / no question may close on it, as a Cancel.
- **Escape in a field** (a name, a typed value) puts the old value back and stays; a second Escape closes the
  panel (the zone panel included). The same in every editor and dialog (New profile: a first Escape empties the
  name, a second closes it). How: egui drops a field's keyboard before the frame that reads Escape, so each frame
  notes whether a field had it.
- **Ctrl+Z and Ctrl+Y are ignored** while a dialog or the conditions editor is open (silent changes are bad
  changes); the editors with an undo of their own keep it.
- **"Name taken"** is orange everywhere, worded as "Another mode has this name" (preset, group…). New
  profile too: the field outlined in orange, the words under it, Create grayed until the name is free (else it isn't
  clear whether a profile was made).

- **Loading at launch**: until the
  launch's look lands, never a half-filled GUI: **the spool-up waiter**.
  **With the doctor in it** (sketch
  [spool-up-doctor.html](gui/spool-up-doctor.html)): the gauge beside **one list of compact status rows**,
  the launch's steps and the doctor's groups merged so nothing is said twice (Devices, each device lit as it's found;
  vJoy; HidHide; Profile; LEDs; Administrator; Last session); each row gray while waiting, a spinner while its check
  runs, then its level's sign in shape with its result on the right; the gauge follows the rows that landed. **A slight
  sequence**: rows turn green at most
  one every 150 ms, in the order they really landed. **Once all landed, 2.1 s to look** (a [default time](#default-times)), "Click to continue" under the gauge; a click or a key goes on at once.
  **Then it fades out in 300 ms while home fades in under it** (a
  crossfade, so no pop at the fade's end). Display only: the engine
  never waits for it. **Then home** with the doctor's results
  there: all green, nothing more; **red: the doctor's window opens over home on the first issue, its card open**,
  **at every launch while it's red**;
  **the profile red: the profile's list opens over home** instead (the doctor is the setup's
  only); orange: the footer says it, the doctor waits for a click.
  **Always shown, the hold always at its end** (with a
  threshold at 200 ms, a 0.19 s start would go straight home and a 0.21 s one take 2.3 s).
  **The first run plays it too**: the scan
  goes on behind the opening words; once they close, the waiter replays the launch, its rows landing in their real
  order with their real results (a short beat each), then the hold. A step past **5 s**
  says what's slow under the gauge, it never just spins. **A probe that hangs lands as a problem**:
  each probe
  has 10 s (the same as Switch on's own wait), the device listing 15 s; the devices' own 10 s count from when their
  probe starts reading, once the listing and HidHide's answer (or its 10 s) are in (else a hung
  HidHide would cut them short). Past it, its row lands as "vJoy didn't answer" (red), "HidHide didn't answer" (orange:
  the devices still work), "Windows didn't list your devices" (red: the listing late) or "Couldn't finish checking your
  devices" (orange: listed and working, their details' reading hanging; a used device not listed still red beside it,
  its chip gray), the
  gauge reaches 100 % and the doctor opens on it; the doctor asks again by itself right after. So every row always
  lands and no click is needed before. Rows land once all the facts their checks read are in (HidHide's after the
  devices: its red reads them), the sketch's order kept for display. The same screen can serve later waits (the
  doctor's checkup).
  **As built**:
  - **The landing order** (`sidestick_doctor::landing`): a row lands once every fact its checks read is in, the checks
    they wait for included (`Group::reads`, pinned by a test on 1,680 fake setups: a landed row is the whole check's
    row). So vJoy, Administrator and Last session land on their own; **HidHide after the devices; Devices and LEDs
    after vJoy and HidHide too** (the devices' setup waits for both, and "offline" vs "hidden from us" reads HidHide).
    The Profile row lands with the first home (the profile's load, its level the worst of its findings; "none yet"
    without a profile). One evaluator: the report so far is the light check on the facts in, the rest as on a bare PC.
  - **The probes**: vJoy and HidHide each on a thread of their own, the administrator and the last session beside
    them, all started before DirectInput's listing; the devices' and LEDs' once the map's first look is in. A partial
    report never reaches the doctor's last report: Switch on waits for the whole one, as before (`ON_WAITS`).
  - **A probe that hangs**: `doctor::PROBE_WAIT` (10 s) per probe, from the launch (the devices' from the map's first
    look; their probe stops waiting for HidHide's settings at HidHide's limit); `device_map::START_WAIT` (15 s) for the
    listing. Past it the fact is `VjoyFacts::NoAnswer`, `HidHideFacts::NoAnswer` or `DeviceFacts::unlisted` (the
    administrator and the last session taken as "no"); the checks depending on it wait. The start waits for the whole
    report, so home always gets the verdict. A timeout makes the doctor ask again after the calm.
  - **The slow line** names the first row not in past 5 s ("Windows is slow to list the devices…").
  - **The device chips** (the profile's devices, every bound one without a profile; roomy, as in the sketch) light
    together: DirectInput lists them in one call, never one by one. The rows' text sits against their right end,
    their sign and name left; the doctor's window keeps its text after the name.
  - **The first run's replay**: once the opening words close, the rows land in the order they did, one per 220 ms
    beat (`loading::BEAT`), then the hold. The opening words after an update replay it too.
  - **Home after it**: red setup, the doctor opens on its first red group, its cards open (not on the first run, its
    doctor opens anyway); the press that ended the waiter never reaches home. A red profile's list already opens by
    itself while Off (an orange one too, as before); setup and profile both red: the doctor on top of it.
  - **No waiter** (the tray start, `--on`, the controller restarted): the plain wheel and its line until home.
  - `launches.log` marks "the waiter: every row in" (the launch's time as before); "the GUI filled" now comes after
    the hold. Dev builds: `SIDESTICK_LAUNCH_SLOW` (COMMANDS.md).
- **Renderer: `wgpu`, not `glow`**: `glow` saves
  memory (232 MB private bytes against 483, 138 MB working set against 162) but doesn't start faster or use less
  CPU, and it makes OpenGL 3.3 mandatory; `wgpu` falls back to DX12 / Vulkan / DX11. The few gains
  aren't worth it.
- **The window behind a game**: (1) while one of
  our windows has the focus, our process asks Windows for the **high GPU scheduling class**
  (`D3DKMTSetProcessSchedulingPriorityClass`, the highest without admin rights; never "realtime"), back to normal
  when the focus goes, so we never take the card from the game while it's in front; (2) the fallbacks, in
  order: `[gui] drawing = "dx12"`, the card through DX12 instead of Vulkan, then
  `drawing = "cpu"`, wgpu on DX12's WARP (Windows' software drawing); read at launch; set from the big overlay's Settings, Drawing. Windows refusing to go back to
  normal is asked again each frame (never high with the game in front); the GPU's use is the busiest chip's. The session log
  records the adapter, the priority Windows holds, the redraw delay and the GPU's use.
  Seen on a real PC (2026-11-12): wgpu picks Vulkan on a Radeon and Windows accepts "high". **To rule it out in a
  GPU crash**: `[gui] gpu_priority = false` never asks Windows (on by default); a lost GPU
  device writes wgpu's reason in the session log.
- **The GUI's principles** (layouts from scratch, not from JG-Ex):
  1. **SideStick is not the main character**: it eases complex game / sim setups for the user and the game. The
     GUI is the simpler view of a complex architecture, and what makes it work or not. Two moments: at the desk
     (setup, tuning: the GUI) and in game (a glance at most: overlay, sounds, LEDs, never the GUI).
  2. **Looks simple, isn't hidden**: a plain button looks plain; conditions, modes and "who wins" show only once
     used, but what drives an output is always visible.
  3. **Setup help is the doctor's job**; the GUI shows its result as one status light ("all good" / "2 things to
     fix → open").
  4. **Modes high, as a lens** (like Maya's render layers and overrides): a mode selector at the top, always
     visible; the whole view (devices, inputs, stacks) shows what the profile does in that mode. Each input shows
     whether it's inherited (dimmed in its mode's color) or overridden in this mode (highlighted). The mode tree itself is edited from
     the profile view.
  5. **Where a value comes from: on hover** (no click: too much friction), a click pins it open to follow a chain.
  6. **Editing by engine state** (DESIGN "Engine states"): **Off**: edit in the GUI only, the mode to edit picked
     in the selector, the sticks change nothing in the engine's state. **On**: live; a mode switch on a device
     really changes the mode, the view follows the current mix, edits apply to it, with no question (Off and On,
     nothing else: views and navigation, point 4).
  7. **Press to find, not to jump**: pressing a device input highlights it in the GUI (Off and On, by default);
     jumping the view to it needs a modifier key held (otherwise too intrusive). **Scrolling counts as jumping**:
     a plain touch only lights its row where it is, the list never scrolls to it; only Ctrl +
     press scrolls it into view (a VPC axis that also presses a button made the list jump there and back).
     **While On**: the same,
     from the engine's own readings, never a second reader of the devices. As built: the controller sets a
     flag the engine reads once per update; while it's set (one of our windows focused, the main one on any view or the live output,
     "Live output display" point 2), each
     device's first readings are the reference, then only readings that changed are compared, with the finder's
     rule while Off (a press, a hat pushed, an axis moved 15 %). Cost measured (debug build): 0.02 ms per update on
     average, 0.35 ms at worst (a touch waking the GUI); in `run --stats` and the session log ("press to find").
     Nothing but the flag's read while not asked.
  8. **Editing a value that belongs to another layer**: the GUI shows where it comes from; editing it from a
     layer it doesn't belong to, the GUI says so and asks: change it in its own layer, or copy the stack into
     this layer to edit it there.
     "This layer" is the top of the mix, as when the stacks are applied: with Base + Combat + Missile, a change to
     an input defined in Missile goes to Missile, no question; an input whose value comes from a lower layer gets
     the question. Asked once per input: a copy then lives in this layer (no more question), "change it in its own
     layer" is remembered for that input; another input is asked again (an axis and a button may need different
     answers). If testers find it tedious: a global setting "ask once per layer change", with a very red warning
     (unsafe practice).
     **The question is Off's only**, with
     three answers; On asks nothing ("Editing across modes, Off vs On" below).
  9. **Editing across modes, Off vs On**. Off asks, On shows:
     (a) **Off**: editing an inherited stack asks, with 3 answers: copy the parent's stack here, start fresh, or
     go to the parent layer (the view switches to that mode, same device and input). Clear and separated: the
     "edit 101" while the user learns the app and builds the profile. (b) **On**: no question, no
     restriction. The active modes are the user's hands; a compact mode tree (folder-browser style) shows the
     live mix, each stack shows the mode it comes from, and any stack is edited where it lives. For tweaking and
     live tests once the user is at ease. (c) Hovering a stack from another mode blurs it and brings three
     buttons: **Edit** (it, in its own mode), **Copy** (to the top of the live mix), **New** (start fresh there).
     It's taught by **the walk "Modes on the actions page"** (DESIGN.md
     "Each editor's help"); "Reset all tutorials" in the big overlay's Tutorials tab brings the walks back. (d) How a stack shows
     its mode: several ways are possible (the device color trail already uses
     color; a chip with a dot and the mode's name is one option). (e) **Each mode has a color**, picked in the
     mode tree editor, by default from a palette avoiding the severity colors (not from its LEDs: often red /
     green, and a mode may paint several or none).
     (f) **Off, as built**: the hover's three buttons **are**
     Off's question (no box asking the same thing; one comes when the user starts editing an
     inherited stack: "+ Add", a click on an action). Edit looks at the stack in its own mode (same device and
     input); Copy gives the mode looked through a copy of all the input's stacks there (zones and conditions
     included, placed right after the originals, so the profile's order between inputs driving one output stays);
     **New is an empty stack**: the mode is then in charge of that input and **it does nothing there** (nor in
     the modes inheriting from it) until actions are added, as the engine already picks the first mode with a
     stack, empty or not. **The last entry removed, the stack dies**: the input back to its
     default look (no header, no "does nothing here"), inheriting again in a child mode; "New" is the one way to
     keep an empty stack on purpose. **An empty zone is a dead zone**, same day: its last stack gone and no
     condition reading it, the zone goes from every stack defining it, with its name (a stack left empty dies
     too). A zone a condition reads stays: a trigger, in use. Both are edits (saved, backed up, Ctrl+Z). On's version ("Copy to the top of the
     live mix") comes with the live views.
     (g) **Back to inheritance, and the first stack of an input**:
     - **The stack's header**, between the device color and the mode color: **the input's name** ("X axis"; a
       merged axis "X axis · merged into Brakes" in green, with its "?"), and a **"···"** on the right. Its first
       item, in a child mode with a stack of its own for that input: **"Use {parent}'s stack"**: this mode's stack
       goes (asked first, in yellow; Ctrl+Z), with the zones only it defines, and the input inherits again; the view
       stays (moving to the parent is confusing). Never refused: a
       condition reading such a zone becomes broken (C13). Not in Default (no parent): no
       "···" there while its menu would be empty.
     - **"+ Add" on an input with no stack up the tree, in a child mode**: the first pick asks *"Nothing above
       Ground has a stack for X axis. Add it in {parent}, for the modes under it too, or in Ground only?"*:
       "In {parent}" (first; the view moves there), "In Ground only", Cancel; outlined in yellow. The parent, never further up: a
       grandchild's question names its own parent.
- **Views and navigation, in one place** (a summary of the decisions below and above):
  1. Two views: **home** (start-up and health check: profile, games, device cards, Switch on / off) and **editing**
     (devices → inputs → stack, seen through a mode). **Home is the main view**, where information at a glance
     lives. The simplest split: **home is the profile view** (see and edit
     the profile), **editing is the device view** (edit what a device's inputs do).
  2. The GUI opens on home. A click on a device card goes to editing (a click on an unused card does nothing: its
     ⊕ adds it). Once editing, the GUI stays there; going home is the user's action (e.g. to edit or
     create another profile), never the app's. **"Switch on / off" is the same on both views** (point 4).
  3. The status light (doctor) leads home, the problem card first. A new device plugged in offers its check (its
     setup findings, then its card; no "Set it up?"), never forced.
  4. **App states: Off and On, nothing else**:
     **On is live editing**. While On, an edit applies at once; no third state, no Live edit
     button, the same **"Switch on / off"** on home and in the editing view, so no button or behavior depends on
     which part of the GUI you're in. Why: the window costs nothing worth a state
     of its own. Measured on a real PC (2026-11-08, release, 3 devices, ~330 updates/s, one minute each), CPU of the
     whole app: `run` with no window 2.8 %; GUI On on home, visible 2.7 %, minimized 2.2-2.4 %, hidden 2.3-2.6 %;
     update → vJoy 0.04 ms in every case. Home redraws 4 times a second (250 ms); the device view every 30 ms only
     while an input is lit (not measured yet). Memory ~210 MB with the window against ~20 MB for `run`: trivial on a
     gaming rig. The engine never waits on the GUI (its own thread).
     - **Editing while On**: each edit is checked as a file would be, saved, handed to the engine; what it breaks
       shows at once (the red "Conditions broken" notice, C13). The profile is checked again after each edit.
     - **Which mode the editing view shows**: Off, the mode picked in the selector (devices change nothing); On,
       the mode the devices are in, following the mode switches: the stacks that really run (the engine's order:
       the held modes top down, then the base and its parents). On, a
       click on a mode in the tree looks through it, to edit it there, and the view stays
       on it **until the next mode switch**, then follows the devices again; no "back to live" button (the active
       modes show in the tree, a click away). **A Screen's window holds it** where it was until it closes ([G34](EDGE_CASES.md#led-control)). **The tree, kept simple**: the modes active in the engine get the
       background in their color, several at once, shown as the live output shows its mix (Default only alone);
       the mode looked through gets the outline; no "held" tag. **Copy keeps Off's logic**: to the mode looked
       through, so following the devices, the top layer of the mix ("to the top of the live mix", point 9 c).
     - **Off asks, On doesn't** (GUI "Editing across modes", point 9): the "edit 101" questions are Off's; On edits
       where things live, no question.
     - **The app lives in the tray, the window is a view into it**.
       **Built**; where an "As built" line further below
       differs, these points win.
       1. **The dot has a thread of its own**, with its own Windows message loop, talking to the controller, not
          to the window: window or not, the dot and the engine run on.
       2. **Going to the tray closes the window** (about 1 s to
          open again is fine), its graphics memory freed; the dot's "Open" (or a left click) makes a new one.
          Starting in the tray makes no window at all. The silent open behind the game makes a new window there.
       3. **A window crash stops nothing but the window**: the crash file is written, the engine stays On (no
          switch-off, vJoy not set neutral, the LEDs kept), the dot turns orange and a new window opens behind the
          game, silently, as an orange notice does, saying **"The window crashed but SideStick stays on"** (where it shows: the reopened window's notice, and the dot's hover while no window is open).
          **Sounds**: in game, the crash plays Windows' "Exclamation" (a new, softer
          cue: the controls still work) and the stop after the 4th crash "Critical Stop" (as the app stopping by itself
          does). Off in `settings.toml` as any kind: `window_crashed = false`, `run_stopped = false`. As built: the GUI
          hands the running engine these notices (`GuiSide::say`, taken at its next update and once more as it stops),
          which says them its way: the console line and the cue. Only while On (no engine, no sound; Off, the controls
          are off anyway).
       4. **No crash loop**: **at most 3
          new windows within 10 minutes**;
          a 4th crash in that time stops the app as a closed window does (switched
          off, vJoy back to neutral, the LEDs back, the crash files kept): a panic at every frame must not loop.
       5. **Checked**: eframe opens a new window in the same process after one
          panicked (winit catches the panic, resets its loop and lets it unwind; `run_native` runs again), each on a
          new GPU device. What the window owned (egui's memory, open editors, the notifications list) is lost: the
          new one opens on home, with the notice.
       **As built, the window's part**:
       - `window::open` runs one window after another, each inside a `catch_unwind`; the GUI's side of the link
         to the engine is shared by the windows (a crashed one lets go of it: tested), so the engine never sees a
         window go. The engine's ways to wake the window (its wakers) are replaced by each new window.
       - After a crash the controller is told what the window had open, closed: press to find, the live views and
         output, the LED canvas (its cover off the devices), the pre-map and Games dialogs, an edit group, a delete
         question (`GuiSide::window_gone`, also after a window closed to the tray).
       - The new window waits while a game runs in exclusive fullscreen, then is made hidden, put under every
         window, and shown by eframe not activated (winit's `SW_SHOWNOACTIVATE`): the focus stays in the game
         (tested with a focus watcher: it never moved). The notice: orange, `WindowCrashed`, "The window crashed but
         the app stays on", with "Show in folder" on its crash file, the file marked
         "restarted" as a helper thread's. While no new window is open yet (exclusive fullscreen), the dot is orange
         at least and its hover says "The window crashed but SideStick stays on"; its menu still answers.
       - `SIDESTICK_GUI_PANIC=<seconds>` crashes every window that long after it opened, to test it (COMMANDS.md).
       **As built, the dot and the tray**:
       - **The dot's thread** (`tray.rs`, `Dot`): it makes the icon and runs a plain Windows message loop, with a
         timer once a second; each tick it reads the engine's state, home and view straight from the link
         (`DotHandle`, the same shared views the window reads; no channel to the controller, which waits for every
         sender to go at the end) and sets its color, hover and grayed "Switch off" (`tray_rule::dot_shown`, tested
         anywhere). The menu and a left click don't act themselves: they hand an ask (Open, Switch off, Quit) to the
         GUI's thread and wake the window if one is open. Dropped at the app's end, the thread is told to quit and
         joined: the dot leaves the tray.
       - **Going to the tray** (`[gui] tray`, switching on): the window closes itself (eframe's `run_native`
         returns, its GPU device dropped) and the GUI's thread waits in the tray (`window::in_tray`): once a second
         it takes the notices (kept for the next window), lets go of held inputs, and opens a window for the dot's
         Open or Switch off (in front, on home for Switch off), for a switch on at the start that can't go ahead by
         itself (in front, its reasons), or behind the game for an orange or red notice while On or the engine
         stopping by itself (once exclusive fullscreen is over). Quit ends the app (switched off), never
         asked ("Quitting" below). Never in the tray without the dot: if it can't be made, the window stays.
       - **What lives on between windows** (`Kept`): the notifications (their clock too: a toast's time), what
         the silent open has seen, the tray's rule. Lost with a crashed window (point 5); after a crash the rule
         takes the state as it is, so a window reopened while On doesn't go back to the tray at once.
       - A new window is made in front (`with_active(true)`) or behind (the same way as after a crash: put under
         every window before eframe shows it not activated); there's no hidden window any more, no
         `SetWindowPos` show. The dot's Open while a window is open brings it to the front, where it was.
       - **Measured** (debug build, an AMD card, On): window open about 200 MB working set
         (500 MB committed), closed to the tray about 130 MB (190 MB committed): a third of the working set and
         most of the committed memory freed; started in the tray with no window ever made, 45 MB (18 MB). The
         tutorial says "about a third of the app's". Opening it again takes about 0.25 s (from "opening the window" to "the GUI filled").
     - **Quitting**:
       1. **The window's ✕ (and Alt+F4) while On asks**: "Quit SideStick?",
          with **Go to the tray** (the default, on Enter), **Quit** and **Cancel**. Off, ✕ quits at once
          (nothing to lose: every edit is already saved).
       2. **The dot's Quit never asks** (quitting from its menu by accident is hardly probable).
       3. **No "don't ask again"** (a box checked once would close the app by surprise later).
       4. **Minimize is a plain minimize** (the taskbar, the window kept as it is); only Go to the tray closes the
          window and frees its memory, as switching on with `[gui] tray` does (about 0.25 s to open again, on home). Go to the tray works whatever `[gui] tray` says: the dot is always there.
       5. **Windows shutting down or logging off never asks** (EDGE_CASES E5): the app switches off cleanly.
       **As built**:
       - **The rule** (`quit_rule.rs`, tested anywhere): "Switching on…" counts as On, "Switching off…" as Off. eframe
         hands the app's own close back as a close request, like the ✕, so the app says "we close ourselves" before
         each of its own (Go to the tray, the dot's Quit, the question's Quit); the flag is used once. A second ✕
         while the question shows keeps it. The macro editor still cancels Alt+F4 while recording (Off: no question).
       - **The question**: an orange box over a shade, the warning boxes' look: the question as its title;
         under it "Quitting switches off: vJoy back to rest, every button let go." and, faint, what Go to the
         tray does. Go to the tray outlined (the default: Enter), Quit,
         Cancel on the right (Escape, or a click on the shade). Read before each frame: a minimized window asked
         from the taskbar comes to the front with the question, and it shows over the loading screen too.
       - **The dot is always there**, so Go to the tray always has
         its way back. If the dot can't be made, the question has no Go to the tray (Quit and Cancel only).
       - **Shutdown** (`shutdown.rs`): winit ignores `WM_QUERYENDSESSION` / `WM_ENDSESSION`, so the dot's thread keeps a
         small hidden top-level window of ours (not message-only: those get no broadcast). It never holds the
         shutdown up; on `WM_ENDSESSION` it sends Switch off and waits for Off (the engine's fail-safe: vJoy neutral,
         keys up, the LEDs back), at most 4 s (Windows says "an app holds this up" after about 5), then asks the
         app to quit. Window or not (in the tray). **Windows asks only an app none of whose windows looks hung** (a
         thread with a window that hasn't read its messages for 5 s): otherwise it waits, then ends the app unasked.
         So the drawing never uses wgpu's OpenGL (its hidden window's thread never reads them: Vulkan or DX12 only),
         the GUI thread's wait in the tray reads them (winit's hidden windows live on it), and nothing on the way out
         writes to the console (gone at a logoff: a write ended the app). Found at real logoffs
         (EDGE_CASES E5). Not covered: no dot (no tray at all) means no watch; the LED
         canvas open while Off isn't handed back first.
       - **The app's name in one place**: `app.name` in `en.toml`; every other text names the
         app `{app}`, filled when the words load (the window title, the dot's hover, the question, the tutorials,
         the pre-map). Only the CLI command (`sidestick bind`) and the backups folder's name stay written out (a
         test checks).
     - **The tray, two options**, both off by default: **"Go to the
       tray when switching on"** (`[gui] tray`, built) and **"Start in the tray"** (launched with Windows, switched
       on by itself), a comfort, not a speed need. **As built** (`[gui] start_in_tray` or
       `gui --start-in-tray`): no window is made at all ("The app lives in the tray" above), the dot
       shows, it switches on by itself; a window opens when that can't go ahead by itself (go / no-go refuses or
       would ask first: its reasons show), behind the game when the engine goes Off by itself, or at once when the
       dot can't be made (never in the tray without a way back). Starting in the
       tray doesn't make later switch-ons hide the window: that's `[gui] tray`. **Starting with Windows itself**
       (a `Run` entry for the current user) isn't built: it needs an installed exe path, so it comes with the
       installer, as an option in the global options.
       **Silent open behind the game**: in the tray while On, an **orange or red**
       notification opens the window **behind everything, never focused** (Windows' `SetWindowPos` to the bottom,
       no activation), so it's already there, showing what happened, when the user alt-tabs out. **Only if it's
       completely silent in every setup**: no focus change, no
       flicker, nothing in front, exclusive fullscreen included. While Windows says a game runs in exclusive
       fullscreen (`SHQueryUserNotificationState`: D3D full screen), it waits until that ends. **Built and tested in game** (WoW, Star Citizen in exclusive
       fullscreen; no flash, no focus change, the window there at the alt-tab). As built ("The app
       lives in the tray"): a new window made behind, as after a crash (put under every window while still hidden,
       then shown not activated); the notices are taken in the tray (once a second); the bell in the notice's
       color, nothing read for the user. The window opens where the last one was (**across launches too**, `[gui] main_window`, saved
       as it closes when it moved, maximized kept; **centered on the main monitor** the first time or on a monitor gone), behind the game **restored, never maximized** (a maximized one came on top of the program in front; Windows has no maximize-without-activating), and maximizes again the first time the user brings it forward. **The engine stopping by itself** while in the tray opens it
       the same way, behind and waiting out exclusive fullscreen (the controls are dead already,
       no focus pulled on top of that); "Switch off" from the dot's menu still brings it in front (asked for).
       **No profile switch from the tray** (it
       would fight auto-switching, the game in front deciding; a profile for an unlinked app is one click away in
       the GUI). The "On and off" tutorial says edits apply at once while On and
       that the window can go to the tray; it says going to the tray frees memory once the window is closed there
       ("The app lives in the tray" above), **with the number measured**: "about a third of the app's".
     - **The numbers, geeky on purpose**: while On the footer shows the update rate, the
       thinking time per update, the app's CPU and its memory; the tray dot's hover shows the same (Windows
       cuts a tray tooltip at 127 characters: short). Sampled once a second, off the hot path (the stats `run
       --stats` keeps already, plus the process's CPU and memory from Windows). **As built**:
       "331 updates/s · think 0.03 ms · CPU 2.7 % · 212 MB" (average thinking over the second, the whole app's CPU
       in % of one core, its working set); the hover: "SideStick: On · " and the same.
     - **As built**, the tray: the icon is a dot, **there Off too** (whatever `[gui] tray` says), in the
       worst problem's level (the setup's and the profile's, as the footer counts them), else green while running
       and gray while Off (`tray_rule.rs`). A left click opens the window on home; its menu's "Switch off" is
       grayed while Off; "Quit" switches off and ends the app, never asked. The dot keeps itself current on its own thread, once
       a second ("The app lives in the tray" above), and a window comes back by itself when the engine goes Off (its
       reason shows): behind the game, never focused ("Silent open" above).
     Engine states as the user sees them: **Off / On**.
  5. Editing by state: **Off**: edit in the GUI only, the mode picked in the selector, devices change nothing.
     **On**: live, mode switches on devices change the mode, edits go to the top of the mix, with no question ("Off
     asks, On doesn't", point 4).
  6. Pressing a device input highlights it (Off and On); jumping the view to it needs a modifier key.
  7. **Notifications in the GUI**: a column on the right, in both views, collapsed by default;
     a notification button bottom right opens / collapses it. A new notification shows as a toast bottom left (Hold inputs' key bottom right: "Hold inputs")
     (on by default, whether a game runs or not), stays a few seconds, then shrinks and moves into the button and
     joins the column. Severity as a colored outline, the same coding as the rest of the GUI.
     Also: (a) a red flag doesn't fly away by itself, it stays until clicked; (b) the button shows
     the unread count, outlined in the color of the worst unread severity; (c) repeats merge in the column
     ("×3", as in `run`). The in-game overlay is derived from this but a separate thing.
     **Toasts that stack** (from Sonner, a React toast library; sketch
     [toast-stack.html](gui/toast-stack.html)): (1) **the newest toast in front, at most 3 shown**, the
     older ones tucked behind it (smaller, their top edge peeking out), the rest waiting their turn behind them (a
     USB hub's hiccup never fills the corner; past **3 waiting** (6 in the stack at most), the older ones that aren't red go straight to the
     bell, the stack saying "+N in the bell"); the mouse over the stack
     spreads it into a list, away folds it back (**a click on the folded stack doesn't dismiss**, it spreads it; a click on a
     spread toast dismisses that one);
     (2) **a toast's clock runs only while it can be seen**: among the 3 shown, the window in front and not
     minimized, no tutorial's shade over it, the mouse not over the stack (one is never missed behind the game); (3) **one toast that changes
     as things happen** ("Looking for your devices…" → "4 online"), "one toast per story" applied to a wait: **every
     wait does the same**, each wait a story of its own in core. **The waits** (those that end by themselves): "vJoy is being changed", vJoy or a device
     not answering, a device offline → back ("Looking for your devices…" stays silent;
     Ctrl+Shift+A's "ready" replaces its "taken" in place but keeps its clock, not a wait). **As a wait
     runs, no clock** (a red one still stays until clicked); **its end changes the same toast in place**, a fresh 6 s, its own
     words ("vJoy is ready", "vJoy answers again", "Windows lists your devices again", "Your devices answer again",
     "HidHide answers again"; a device's "back after 1.2 s"). Past 3 waiting, the oldest that aren't red go to their home (the bell for an event),
     waits included (a hub's hiccup); a wait clicked away or in the bell: its end comes as a new toast; **a safety net**: a
     wait 30 s in view gets its clock (an end that never comes). Which notices are a wait and which story each belongs to:
     core's `Notice::waits` and `Notice::story`. In place holds for every story's next turn, not only a wait's (a
     finding's "fixed" or "worse", a device's "gone"). Red
     still stays until clicked, a click still dismisses, a timed-out toast still goes to its home (the bell for an event:
     doctor, "Every toast has a home"). **A toast that asks**
     (the setup findings' "Later" / "Calibrate" or "Set up", while Off)
     **waits for its answer and stacks like the others**.
     As built: no ✕, no clock, never sent to the bell (like a red
     one); its buttons only when the share's toast would ask (Off, no doctor, first run, dialog or setup walk over it), else a click
     puts it away; "Calibrate" opens the doctor's walk
     over its devices; once calibrated, its "fixed" takes its place. **The share's toast stays apart, above the stack**.
     **On the right, a stack of its own**: Hold inputs' key and what an update of SideStick did, which have nothing to do with the footer's
     left part. The left side never covers them nor takes their places: after an update, the setup's questions wait on the left.
     **Spreading and folding slide in 150 ms** (eased; the front toast stays put, only the ones behind move). The rest of the movement's feel (a toast arriving, shrinking into
     the bell) is still to try (IDEAS.md "Toasts that stack"). Performance: drawn once, then idle; a redraw only while a toast moves or its clock shows.
     **"Clear"**: a small button right of the column's "Notifications" title, shown only when
     it has something to clear (once empty, it reads "Close"); it removes the yellow, blue and gray ones for good (the session log keeps them),
     no undo; red and orange stay, still unread if they were. **Then "Clear all"**: after that
     click the button turns into "Clear all" (until the column closes), which empties the column, red and orange too
     (what's still wrong shows in the footer, the doctor and the cards: the column is history); with only red and
     orange left, "Clear all" at once. **Then "Close"** (a third stage): the column empty, the
     button reads "Close" and closes it.
     Then: the column collapses, so its button lives in the permanent part of the GUI (a
     status bar at the bottom); the toast must read well in dark mode (a solid background, full color); full
     colors for the severities: the outline style kept, in the levels' colors (GUI "Levels"), fully saturated in
     notifications, with a fine outline (full colors pop: thin is enough); the toast on a solid background, so it reads in dark mode. Exception: the bell button is filled with its
     color. **Doctor and notifications**: home shows the current state (cards, status bar
     "setup broken: needs a fix"); the column shows the changes as history (a check turning red, or green again); a check
     that keeps passing is never a notification.
  8. **Modes are edited from the actions page**: the gear beside "Modes" opens the mode
     tree editor: add / remove modes, edit the tree's structure, and per mode its LED layer (the LED canvas is an
     option of each mode there). Switching modes is an action in a stack, so it lives in the device view; no
     mode switching in the profile view (several inputs can switch the same mode). One direct connection
     between the two views, less confusing. In the device view, the mode selector only picks the mode you look
     through; a gear beside it opens the same mode tree editor over the device view.
     **The mode tree editor**: a real top-down tree (Default at the
     root, lines from parent to children), no level labels; a "+" beside a mode adds a sibling, below it a child;
     **drag and drop** a mode onto another to make it its child (egui has drag and drop built in). A side panel
     for the selected mode: name, parent, what it changes ("5 inputs on 2
     devices"), the LED layer button, rename, make start mode, delete (showing what goes with it). Overlay or
     base isn't set here: it's how a mode is switched (hard / temporary / toggle), in the device view.
     Details: Default can't be moved (the root); a mode can't be dropped onto its own
     descendants (no loop: the target doesn't light up); a drop that changes the parent asks "Missile will inherit
     from Flight instead of Combat: are you sure?". "Switched by N inputs" stays in the panel, a count only.
     **Deleting a mode, and its color**: its children **move up** to
     its parent (the question says so: "Missile will move under Default"), keeping their stacks; what reads it goes
     with it: its stacks (a zone defined only there with them), the switches to it (a stack left empty dies), the
     "mode is active" conditions on it, its LED colors and its merges' switches, listed in the question
     ("Combat has: stacks on 2 inputs, 1 exclusive zone, 1 switch to it" as bullets, then "All will be removed with
     it. Are you sure?"); a condition reading a zone that goes with it turns broken, as for any zone deleted (C13). The start mode deleted, its parent
     starts. Ctrl+Z brings it all back. A mode's **color is picked from palette swatches** in the side panel (no
     free color picker), away from the severity colors; a new mode takes the first one no mode uses, written in
     the profile so a delete never shifts the others'. **Sixteen colors**.
     A **new mode's name** comes selected, so typing replaces it, and **Rename** sits on
     the name's line, as OK while renaming (a new key press's F13 comes selected in its editor the
     same way). The same swatches pick a **device's color** too.
     **How**: "Color…" in the device card's cog
     menu opens the same swatches (one place: the card holds the device's own things); **one palette, the modes'
     sixteen** (a device and a mode may share a color: the user's call, nothing warned or blocked); a new device
     takes the first color no other device uses; **stored with the device** in `bindings.toml` (per machine, shared
     by every profile, as its baseline), so a deleted device never shifts the others'.
     **As built**: "Color…" under "Ignore this device", its swatches four by four, the
     current one outlined, a click sets it and closes; **On or Off** (only the GUI reads it: the engine reads
     `bindings.toml` at Switch on and its own writes keep the file's color; the live output's drivers take a color
     picked while On at once); **no Ctrl+Z** (the bindings', not the profile's: one click puts it back). A file from before gets its colors on read, the first free one in the bindings' order (the same at
     every read), written with the next save; all sixteen taken, the least used. `color = "#RRGGBB"` in `[[device]]`:
     an older build refuses the file (unknown key), as with `not_used`. **The palette's tenth is an orange** `#E57A35`
     (a gray-blue is too close to the GUI's grays); a mode colored with an older palette
     keeps it (a profile stores the color itself). The swatch is one shared piece (`theme::swatch`; style guide
     "Swatches").
     The editor **floats** as the curve editor does (the page under it dimmed, Done or Escape closes it), not a screen of
     its own (a full panel is excessive); Delete is a real button.
- **Device view, modes and layers** (interactive sketches): the left column, top to bottom,
  holds the **mode tree** (folder style, always open; a gear beside "Modes" opens the mode tree editor) then the
  **devices**: the screen reads mode › device › input › stack left to right, as the location bar does. **Every
  mode has a color** (a dot in the tree; the mode's part of the location bar). The selected mode and the
  selected device: an outline in their color and a quiet tint of it behind. Inputs: no dot; **an inherited input's
  text is dimmed and tinted with the color of the mode its stack lives in**.
  Relative to the mode
  shown: a Combat stack is white in Combat and pink-tinted in Missiles; in Default every row is white. Dimmed, never
  the mode's full color (with full colors everywhere nothing would be readable): the tint sits at the faint
  gray's brightness (54 % of the mode's color), so own rows (white) stay the ones that stand out and the dim /
  bright difference still carries the meaning without color. **Only the inputs list is tinted**: an inherited
  stack's own text stays gray, its color line naming the mode. Sketch: [inherited-tint.html](gui/inherited-tint.html). **The stack column**: no "stack, defined in…" label; under the device's color line, a
  small gap then a slightly thicker line in the color of the layer the stack comes from. A stack from another
  layer shows everything, its text grayed; on hover it blurs and brings Edit / Copy / New, with the tutorial tip
  the first time (DESIGN "Editing across modes"). The same look everywhere helps the user in the mode editor
  later.
  The left column lists only the profile's devices
  (adding one is home's job), and a click on an unused card on home does nothing (no "just look": the card's
  ⊕ adds it). Grayed
  text (inherited, unused, nothing there) in a darker gray than the quiet text, for contrast.
  The **outline colors are a bit more saturated** (device and mode colors on outlines, the color trail,
  the press-to-find light), the white / gray balance unchanged: both palettes (devices in `gui/src/theme.rs`, modes in `core` `MODE_PALETTE`) moved
  30 % of the way to full saturation, 5 % brighter, same hues;
  the devices a bit brighter still (12 % brighter, a touch of white).
  **Hover menus** (on the Edit / Copy / New hover): a hover menu sits in the
  middle of its space, under a discreet header in the quiet gray saying what it's about ("This stack comes from
  Default, another layer. What do you want to do?"). **"…" buttons** have a hover state (a light frame), so they
  read as buttons. Lines that can be dragged keep the normal pointer; the hand shows only while dragging.
  **Adding a button's action**: "+ Add" adds it and opens its editor, where the user picks how
  it behaves; **"Set as default"** there makes new ones of that kind (vJoy button, key, mouse, mode switch) start
  that way, without the editor (`settings.toml`, `[gui.new_actions]`: a user preference, not the profile's). Hints
  show after 0.15 s. A zone's handle or range is **active** once pressed (the arrow keys move it, 1 %), until a
  press anywhere else. The switch's choices read "for good", "while held", "toggle", "back to parent" (not
  accurate for "parent", which means the one under: easier for a human; better wording still to find).
  **Who wins, and the stack's order**: in Off, who wins isn't shown (nothing is live); while On it
  is ("now active"), **only where it's contested**: an axis output with two or more actions, in one
  stack or across stacks (the yellow lines); a lone curve always wins, so it says nothing. Axes only: buttons add up
  (any live action presses it), so nothing wins there. Handed over with the live views (~60 a second, while the
  device view shows), so a condition flipping shows at once ("when it changes", not only at a
  mode switch or an edit). A stack lists its actions in the order they're applied: first at the top, last at
  the bottom (the last live one wins, C10), so what's always at the bottom stays at the bottom; not reversed.
  No hover on inputs you're not on (the one-line summaries and a click do it); later if missed.
  **An output driven by another input too**: a short
  **yellow** line right under that output, on every stack involved ("you can fix this"; grayed in an inherited
  stack): **"driven by Pedals · Right brake"** where the other always wins (this one never counts, C10),
  **"overrides …"** on the one that always wins, **"shared with …"** when conditions decide (then the profile's
  order does), with **"Merge them?"** beside it when there's one other device axis (the merge copies the stack that
  wins today). The tip "Yellow: you can fix this" explains it the first time on an axis; on a button, "Yellow: a
  shared vJoy button" (either one presses it: the axis tip would make no sense there). In Off and On alike (a setup
  fact); while On, "now active" says which one drives it.
  **Every card answers the right click**: an output's card (its line: Edit… when it has one
  action with an editor, **Conditions…**,
  Delete / "Delete all on this output"; on hover, beside its "···", **two icons**:
  a pencil (Edit, one action with an editor) and a bin (Delete); **a double click anywhere on the card** opens its
  editor, an axis's the curve editor), each action line (Edit…, Disable / Enable,
  Delete), a zone's title (Disable / Enable, Delete; a disabled zone is grayed whole).
  **"+ Add" on an axis**: "Single axis", "Split axis", Zone (the merge on the input's "···" only). No LED: an axis
  lights an LED through a zone ("The LED canvas", point 16).
  **The output line has its own menu** (one menu per object): a click on "vJoy 1 X" picks the
  vJoy device and axis, for every action on that output (two curves on it move together); the axes the profile
  already drives, in any mode, are grayed but can be picked. The curve editor doesn't pick the output.
  **Where a new vJoy axis goes** (e.g. for an axis made from a throttle's encoder): a free axis on **the vJoy devices its device drives
  already** (the one it drives most first), then on **the others that exist** (those the profile drives first; not one left alone), then on **a new one**; a taken
  axis only when all sixteen are full. An axis from buttons counts as its "up" button's device, a merge as its first source's. A device plugged in that
  drives no vJoy yet still starts with one of its own: one that exists, that nobody drives and that isn't left alone, else a new one. **A new button and a
  cycle's rows go to the same vJoy device**, and nothing new goes by itself on one left alone, unless its device is there
  already. Only the default: the output line's menu picks any other.
  **No name over the stack**: the inputs column says which input it is; a heading line only
  between several stacks of one input, each with its conditions icon; a single stack's icon is in the header.
  **What it drives vs how**: in the stack, the output line ("vJoy 1 Rz") stays as it is; the
  actions under it (how it's driven) are quieter: smaller text, gray ("now active" stays green). Both sit a
  notch down: the output line a little under full white, the actions a fainter gray.
  **Conditions in the stack**: a condition can be a complex stack of its own (ALL / ANY,
  `not`), so an action doesn't spell it out: it shows the conditions icon (point 6), not `… when button 5 held`.
  Its context menu (right click) has "Add condition". A tutorial tip explains how to reach the
  conditions, the first time an action with conditions shows.
- **The stack editor**:
  1. Adding an action: "+ Add" at the end of the stack opens a menu right beside it,
     drawn over the stack (anchored, like the tutorial tip; the zone submenu opens against the first menu, its top aligned with
     "Zone", no real overlap: egui's nested menus do it),
     offering only what fits the input (an axis: axis output, zone; a button: vJoy button, key, mouse,
     macro, LED, mode switch; an axis's zone submenu offers every one of a button's actions, the zone made with the
     one picked as its first:
     its editor opens at once as in "+ Add to zone", or the kind's default style applies (a vJoy button's
     too); a vJoy button first opens none, as before; the LED grayed when no device has its LEDs set up).
     **Its order**: the actions alphabetical, by their words in the user's language (an accent doesn't count: "Écran" with the E's; a
     grayed one keeps its place), **one dashed line, between the built-in actions and the add-ons only**, then the add-ons by name. No add-on: no line. The same in
     "Zone ›", "+ Add to zone" and on a game's input (`add_list.rs`, pure; a new action lands in its place by itself).
     Each output's heading carries a visible "+" too, to add another action to that
     output (a second curve with conditions). **A zone is an axis range treated as a device button**: "Zone"
     opens a submenu with the button's actions, and each zone shows in the stack as its own group ("Zone
     90-100 %") holding them: **a full button stack**, not a single action (as the engine already has it: a zone is
     a virtual button with its own stack), e.g. throttle above 90 %: the afterburner button, its LED red, and
     Afterburner mode. The mode switch: its own group at the bottom, one line ("→ Combat (temporary)").
  2. **Editing an action, editing conditions, and later macros: an overlay panel**, like the tutorials: the GUI
     darkened, the editor on top, anchored to what it edits. Each gets its own content (the curve editor, the
     conditions stack, the macro steps); the macro panel: point 9.
  3. **Zones belong to their axis**: edited in its stack; a zone's virtual button then holds actions of its own
     (button, key, …), treated as an input of its own.
     **Merges and splits**: (a) **a split stays an axis action's `part`**, shown in the axis's stack, no new
     concept; (b) a merge is shown on its sources ("Merges in the GUI and in modes"),
     no virtual device in the device view's left column, no new screen; (c) the source axes' summaries say "→ merged into Brakes",
     a click jumps there; (d) **a merge belongs to the profile, not a mode** (it applies whatever the mode state;
     stacks on the merge follow modes as any input's); (e) cheap (two reads and a sum / max per update, in the benchmark); in Live
     edit matched by ID, renames carried ("Identity and names").
  4. **The axis action editor**: an overlay panel, **centered in the GUI** (editors are
     centered; messages sit by their anchor), the action being edited left bright and outlined in the stack. On
     the left the curve graph (draggable points, the center deadzone as a faint band; the stick's
     live position as a dot, "in 62 % → out 72 %", in Off and On, as the zone bars, point 8); on the right the setup in the engine's order, one line each
     with its value, edited in place: range, smoothing, deadzones, curve, invert, output limit. At the top the
     preset: **load preset**, save as preset, or the linked one ("Soft pitch · used by 3 axes"). At the bottom
     "Conditions (n)" (opens the conditions editor as a second overlay over this one: consistent for the user),
     "Advanced" (the hidden timings), "Done". **Changes apply at once** (live tuning), Ctrl+Z undoes (and shows in
     the open editor); "Done" closes, **"Cancel" puts everything back as it was when the window opened** (a preset
     edited for every axis too), and a click on the dark part closes nothing.
     **As built**: a value the
     engine refuses (a deadzone leaving no stroke) is kept as it was, said in orange under the lines. The words
     for the curve kinds: "straight", "soft center" (expo, its %), "points"; the stack line uses
     them too, not "linear" or "expo".
     The points on the graph: drag (the ends only up and down: a curve always spans the whole stroke), double-click
     to add, right-click to remove. **Only once the curve is points**: a straight or soft center graph only shows, no
     handles, a drag or double-click does nothing; **"edit points"** (the curve line's third choice) makes it points
     looking the same: a straight one its two ends, a soft one nine, closer toward the ends, under 1 % off at any
     softness ("Each editor's help", the firm way). The plot has a margin, so
     a handle on its edge shows whole. Its deadzones are
     the profile's feel settings, with no "true center" idea: that's the device's rest band, applied before it
     ("Device health"). Presets: "Load preset" links (each with "used by N
     axes"); "Save as preset" writes the file and links the profile's axes with exactly that setup (as `preset
     make`; Ctrl+Z unlinks, the file stays); a linked axis shows its lines grayed, the preset's name and count, and
     **"Detach"** (its own copy; "Detach" in all three preset editors, its hover saying a copy
     stays here and the preset as it is). **Editing a preset for every axis**:
     "Edit for all N axes" beside "Detach" (the hints quote it as it shows), with the count (the count is the warning, no extra question). A file
     shared by several profiles (a preset, later a macro) gets **its own undo, in the window, cleared when the
     window closes**; the footnote says so: "Changes to a preset can be undone until you close this window."
     Ctrl+Z in that window undoes the preset's changes; loading a preset and "Detach" stay profile
     edits, on the profile's Ctrl+Z (one queue at a time). The first save of a preset in a
     session keeps a numbered backup of it, as a profile's does: a safety net, not shown in the GUI yet (how to
     offer it simply: IDEAS.md).
     **Also**: the graph is **1.5 times bigger** than first drawn; the curve's
     **softness** gets its own line under the curve kinds ("Softness"), for a soft center (its expo) and for points
     (how round the curve is between them: 0 % straight lines from point to point, 100 % the smooth curve; stored
     as `softness` on a points curve); the **output limit** split into its two sides (upper and lower); **no
     snapping** of points, but a **"lock the center" option**: when on, the point on the center line only slides
     along it; "used by N" in green in the
     linked preset's line (not in the Load list); deleting a preset ("Axis presets", above). A
     centered curve through points has **one center point** (the first on the center line), drawn in its own
     color, the one the center lock is about; a point added near the line when there's none becomes it, put on
     the line; the Load list's ✕ aligned on the right.
  5. **The conditions editor**: a second centered overlay over the action editor. ALL /
     ANY at the top; one row per condition: the device's color bar, device · input, held / not held / in a
     range (a small bar with the range and, live, the axis's position; drag its ends), its live state, "…" for
     not / delete; a result line ("Now: false (all must be true)"). **A flat list**.
     **One editor at
     every level** (a whole input, a zone, an action), its header naming the level; **a hat direction reads as a
     button** ("Hat 1 ↑ held"; how hats are used anyway); **Ctrl + press picks the input** ("+ Condition" keeps a
     device menu; no "listen": one concept, one way, Ctrl + press already means "point at this input"), without Ctrl
     nothing is added; **ALL / ANY hidden until there are two conditions**. **Zones only**:
     a condition reads buttons, hat directions and zones, never an axis
     range; a range is always a zone, seen on its axis (its bar, the live dot, "used by n conditions"). **Ctrl +
     moving an axis** in the editor offers that axis's zones, and a new one:
     **"Add a zone here?"** beside "{axis} has no zones yet", a quieter **"+ New
     zone here"** under its zones. One click makes the zone **at once** (so "Edit zone" works on it; the editor's whole session, the zones it made
     included, is one Ctrl+Z), from where the
     axis is now to its nearest end (at least 5 % wide), named "{axis} {low}-{high} %", **in the stack that drives the
     axis now**, wherever it lives (a new stack in this mode would take the axis over: EDGE_CASES Z12); its row reads it
     at once. A zone's row has **"Edit zone"**: the view goes to the zone's axis, its panel opens there (the
     conditions editor waits), and closing it comes back. A zone made there and left unread when the editor
     closes (Cancel, or its row removed) **goes as any dead zone**.
     **"Now: …"** at the bottom, under a line, beside
     Done. **No nesting**: the flat list stays; a zone with conditions of its own can still be read (as built, a step
     later), loops refused (C4). Sketch: [conditions-where.html](gui/conditions-where.html). **A light** ("+ Light", none by default: "A condition's light"). No "mode is active" condition
     yet (kept in the data model). The header gives the full context, everything
     else being dark: `curve "precision" · WarBRD Z twist → vJoy 1 Rz` (the device part in
     its color; the vJoy part dropped first if too long).
     **Stack conditions** (on a whole input) use the same editor, from the input's context menu, e.g. the master arm case (RECIPES.md "A master arm switch").
     **Sent once, on Done**: the rows change only the editor's own copy; Done sends
     the whole list as one edit (one Ctrl+Z), Cancel and Escape send nothing. So trying zone B then going back to A
     loses nothing. **A zone nothing reads any more goes**: when Done leaves a zone with no reader and no
     stack of its own, it goes as an empty stack does, a zone switched from A to B included, and **a notice says so**
     ("Removed zone "Hard" from VPC VMAX Prime Throttle · Nothing reads it any more. Ctrl+Z brings it back.": the
     axis it was on named), a typed `ZonesDropped` the GUI
     words, at the yellow level ("you can fix this": Ctrl+Z), so it pops up (blue would go to
     the column only, unseen).
     **As built**: the funnel, "Conditions…" in each place's menu (the stack header's
     "···" for a whole input, a zone's and an action's right click), the rows (color bar, where it reads, held / not
     held or a zone's on / off; on the right true / false live (true green, false orange, never red; the "Now:" line's word too), an "Invert" checkbox and a bin; a hat's name a picker for
     its way), "+ Condition" (a menu by device: Buttons and Hats list only the mapped ones,
     Ctrl + press reaching any; a hat with its four ways; Zones; the merges' zones last) and Ctrl + press (a button reads as
     held, a hat the way it's pushed, an axis offers its zones). The live states read the buttons and hats the
     live views now carry, and a merge's value worked out from its sources (the engine's math), Off too. A zone read
     only by conditions keeps its "+ Add to zone". "Add a zone here?", "Edit zone", "Conditions (n)" in
     the action editor (the action editor steps aside while its conditions are edited, back on Done), a made zone left unread
     dropped on close. A zone read by conditions says so in green on the right of its heading, "Triggers a
     condition" ("Triggers 2 conditions").
  6. **The stack heading line**: every stack starts with its input's name ("Button 1",
     "Z twist") over a thin line; stack conditions show as **the conditions icon** on it, and its "…" holds "Add
     condition" (later: copy, clear). **The conditions icon**: a
     funnel (not a chain: a chain means "linked", presets and games) **at the right end** of a stack's, a zone's or
     an action's line with conditions, beside its "···", lined up like the menu buttons (a whole input's in the header, left of its "···", not on a line of its own under it); **green** true now, **gray** false now, **none** without conditions, in Off and On alike (Off:
     the GUI's own reading, as the zone dots); a click opens the conditions editor. The mode switch: its own group at the very bottom, under a dashed line ("Mode
     → Missile (temporary)"). **A zone is a stack inside the axis's stack**, indented with a left bar: its own
     heading ("Zone 90-100 %"), conditions, outputs, mode switch, "+ Add to zone". The axis's stack conditions gate
     its zones too (EDGE_CASES Z9). The icon's color shows the closed gate; the conditions editor's result line may name the gates above ("also needs:
     Z twist's conditions": to validate in tests).
  7. **Reordering by drag and drop happens within an output's group**: order only matters between actions
     driving the same output (C10); moving across groups means nothing. The mode switch stays at the bottom.
  8. **A zone's range, set in the stack** (`docs/gui/zone-editor.html`): each zone starts,
     under its heading, with a minimal range bar, the same design language as the curve editor (its blue). The
     axis's full travel is a thin pill, the width of the zone's column; the zone a slightly thicker bar over it,
     square ends; a thin handle at each end, solid (stronger than the zone's fill), sticking out below only, its
     ends rounded, its value under it, moving with it (pushed apart
     when two would overlap); no scale and no center mark, even on a centered axis. The axis's live
     position shows as a dot, **the axis as the device reads it, before its stack** (zones are cut on the input), **in Off and On** (the window reads the
     devices in Off anyway, for press to find), and **the zone lights while its button is on**,
     so the let-go margin shows (Z3): lit a little past its edge on the way out. In Off, what it would do (the
     engine's own zone code, nothing sent); while On, what the engine does. **What's handed over**:
     every bound device's axes, not only the shown device's (a merge's live bar needs both its
     devices; the check would save nothing worth counting), ~60 a second, only while the device view is open
     (nothing on home); **a true 60 fps**:
     one frame per hand-over, none when nothing shown changed. **How**
     (`sidestick_gui::handover`): one 16 ms tick for the live views and the live output, so both wake the
     GUI together; an axis counts as changed from its step against the value last handed over: 0.1 % of its travel
     (under a pixel of any bar, finer than the whole % shown), or 3× the noise at rest the checkup and the
     calibration measured on it, the larger (**a step per axis**: with one for all, hands off
     kept drawing; a deadband on what's drawn, never on what's sent; a vJoy axis takes its source's step), everything else exactly (buttons, hats,
     keys, zones, winners, the layout); after a move, the exact value 0.1 s after it stops and once more 1 s after it (**two settles**, armed by a shown
     change only, so noise never wakes the GUI at rest), so a bar shows where it stopped; **the limit**:
     a move slower than about 1.5 % of the travel a second can stop up to a
     step off on the bar (1 % of the travel on the noisiest axes, 0.1 % on the others), and a noisy axis shows one of
     its readings at rest, never vJoy's value off; if testers push back, the step goes and the noise shows as before;
     the first after the window or view opens is always sent. Off, the finder does the same (its reads
     every 8 ms while the device view shows, 20 ms otherwise). The wakes ask egui for a frame in 1 ms (with no delay
     egui draws twice), both on the main window (the live output is drawn inside its frame). **Switching On or Off**, the dots and the lit zone go gray for a moment, while one reader hands over to the
     other. Dragging a handle resizes the range;
     dragging the rectangle moves it, same size. Whole % (snapped), a double-click on a value types it (inline too),
     arrow keys nudge a handle by 1 %. **Unlike the curve, a zone change applies on release**, not while
     dragging (live, a zone crossing the axis would press and release its button in the game); one Ctrl+Z per
     drag. **The bar owns its drags**: one that starts on it never starts a reorder (point 7). **A new zone** ("+ Add
     → Zone → an action") lands in the stack at once, 90-100 % on a one-sided axis, 80-100 % on a centered one, no
     panel. Only this zone shows on its bar. **A double-click on the zone's heading row** opens the zone panel (in place of a "…" on the heading): the same bar (bigger, the axis's other zones shown
     faint), the name with "used by N" (a rename resets nothing, even while On: "Identity and names"; a zone in several
     modes says "Renamed in every mode: Default, Combat" under its name), "Conditions (n)" (it opens the conditions
     editor for that zone),
     "Advanced" (the let-go margin, Z3), "Done". A **tutorial** tip the first time a zone shows: how to drag, type
     and nudge; the double-click on its heading for the rest. The panel opens **centered on the screen and floats**
     (drag it by its background), the zone left bright. **Grabbing a bar** (wide handle areas
     were awkward): one area for the bar, within 5 points of a handle you grab that end (it thickens on hover), inside
     the zone the whole range. A new zone is named by its number ("Zone 1", not "Zone Zone 1"). The "+" on an
     output (point 1) is **for axis outputs only**, at the right of the last curve's line, not on the output's title
     (a second curve with conditions is its one use that is useful and clear).
  9. **The macro editor**: **kept as the LED
     presets**:
     "+ Add → Macro" gives the button **its own macro**, no name (most are
     one-offs); **"Save as preset"** names and shares it, **"Load preset"** picks one, in any profile; a preset is
     linked ("used by 3 buttons in 2 profiles"), its steps grayed: **"Edit for all N buttons"** or **"Detach"**
     (the button's own copy). Renaming, deleting (each button keeps its steps as its own copy, "copied from deleted
     preset") and a preset missing at load as LED presets, except that a missing macro preset's button does
     nothing, with an orange finding (Switch on not refused). Its file: one per preset in the presets folder's
     `macros\`. The repeat stays the button's, not the preset's. An overlay panel like the other editors (point
     2), its steps **in the stack's look**, one line per step, top to bottom:
     - **a tap** names its target and how long it's held ("G · 90 ms"): the release is implied by the time, no "up"
       line; the gap after it is the app's default too;
     - **holding one target across others** is an **indented group**, like the mode tree ("LShift, held while:"
       with "A · 90 ms" and "B · 90 ms" under it): it reads as said; nothing can stay stuck down. **Never a down or
       an up line**:
       holding A then B is "A, held while:" with B nested under it. **Made by dragging**: drop a step on another one's middle and that one is held while it runs; drop above or below to
       place it; a group left empty is a tap again. **One level in the GUI** for now (a hand-written profile may nest
       deeper, still shown). A wait may sit in one (a long hold). The list is one tree in the sketch's look (plain rows
       lit on hover, ✎ and 🗑 at the right on hover), "Add entry ›" (what it presses first: the kinds then each add-on with its catalogue; its card then holds its setting only, the cycle's row's card, no kinds to switch; Cancel or Escape there puts back what it was, a step just added gone) and "Add wait" under it, each target panel its own
       Done; Ctrl + press a device button sets the open step's target, or adds a tap of it. The profile file still writes a group as `down` / `up` around its steps; a hand-written list
       that doesn't nest (A down, B down, A up, B up; an `up` with nothing down) is refused at load, with a
       message saying to nest them;
     - **a wait** is its own line ("wait 200 ms"): it belongs to no input.
     A time either follows the app's default (shown faint: "Faint or own values", Tutorials) or is the step's own.
     **Recording**: only while our window is in front and only in Off (no system-wide keyboard hook:
     anti-cheat software flags those; record here, play in game). Recorded times are kept, rounded to 10 ms, with
     a **"Use default timings"** button that cleans them in one click: the holds go back to the default (faint) and
     the **waits recording made go too** (a wait typed or edited by hand stays). **A recorded gap plays as recorded**: its wait line is the real
     gap minus the default gap after a tap (none under 10 ms: no reason to make the
     macro longer). **Record turns into Stop in the same place**,
     Esc stops too. A device button pressed while recording is
     recorded as that device button. **Keys are read only while our own window is in front** (no system hook): Windows' key state each frame
     (the window's key messages don't tell left and right Shift apart), left and right Shift / Ctrl / Alt told apart,
     a modifier alone recorded; while recording, Alt and Alt+F4 don't reach the window (recording is Off only, where
     Alt+F4 would quit the app); the Win key and Esc (Stop) can't be recorded: picked on the key editor's virtual keyboard after. Device buttons as the live
     views read them (about 60 times a second). **How a recording reads** (as built): the
     recorded steps go after the ones there; a key let go with nothing pressed meanwhile is a tap held as long as it
     was; a key with others pressed while it's down is a group ("LShift, held while:"); a key let go while one
     pressed after it is still down lets go of that one there too (holds nest: a sloppy Shift); our window left
     behind stops it, as Esc does. A recorded wait is written `{ wait_ms = 340, recorded = true }` until edited.
     **vJoy is an output, never an input**:
     recording never offers vJoy; a user who wants a vJoy step changes the target after.
     **"▶ Try it" is a dry run**:
     each step lights up in its own time, nothing is sent anywhere (a real play would type into our
     own window). To try it for real: Switch on, the stand-in game in front. **As built**: Try it sits at the right of Record and "Use default timings" and turns into Stop in its place while it plays (as Record), Esc stops too; one run (the repeat is the button's); it plays while On too (it sends nothing) and on a linked preset; the steps can't be edited while it plays; grayed while recording and with no steps. A lit row is a soft cyan; a group stays lit while its steps run.
     **An input already held at a start never runs its macro** (a macro never runs at startup or
     when a dropped device comes back; the starts of "The LED canvas", point 16: Switch on, a profile switch, a live
     edit, a device back): a macro sends real keys to the game, so it follows the vJoy rule (C1, only a press it
     saw), unlike an LED action, which only shows. The next real press runs it.
     Sketch: `docs/gui/macro-editor.html`. The repeat belongs to the button ("On Button 5: runs once · repeat…"), not to the macro. Nothing
     reaches the game while recording. The steps list is its own (`macro_steps.rs`, with the indented "held while"
     group), not the LED editor's (`steps_list.rs`); the LED editor's list took its look (the style guide's "Steps list").

- **Tutorials**:
  one small system the whole GUI uses. A tip shows the first time a feature
  is met (first hover on a stack from another mode, the doctor's first run, …), with "never show again"; which tips
  were seen is kept in `settings.toml`; "Reset all tutorials" (the big overlay's Tutorials tab, below) brings them all back. Tip texts in the translation files.
  **How a tip looks**: an overlay over the whole GUI, a pause to say what's
  happening: the rest of the GUI darkened (a translucent layer), the part that matters left bright, the tip next
  to it (it may cover other columns). Each place must look good without its tip too. First use: the stack hover,
  three buttons stacked vertically (Edit / Copy / New) over the blurred stack, the tip on their left over the
  inputs list.
  **Global rule**: a message never moves a GUI element; it places itself as close as it can to
  what it refers to, its anchor (here, the three buttons: the tip sits right beside them, over whatever is next).
  **Live line**: a tip about editing ends with a small
  colored line saying whether it works while On: green "Works while On", red "Off only", a little bigger than small text (11 points:
  small text reads too small). The green one may add a short
  "how" after a colon when it matters ("Works while On: applies when you let go"). Only tips about editing carry it (today: the two-curves, the two yellow and
  the faint value tips, all green); the others (switch, cards, bell, scale) don't.
  **Contextual tips** (the GUI stays minimal: a full tutorial would
  overwhelm and lose users; a grayed line looks passive): a tip shows **the first time a kind of thing shows in
  a stack you can edit**, not on the act of adding it, so an automatic first assignment gets it too (the first
  output with two curves, a zone's double-click; the first curve and the first button action have
  the walk "After the pre-map" instead). **One at a time**: when
  several are due at once (an existing profile opened), one shows and the others wait until their thing shows
  again. Each editing tip carries the live line. Getting it to feel right needs a test
  round of its own, from a new user's point of view, once the app is comfortable.
  **Browsing the tutorials** (sketch
  `docs/gui/tips-browser.html`): the **"?" next to the bell** in the footer is the one way in: a click **opens
  the column** on the right, like the notifications, **no menu**; a classic ✕ in its heading closes it. **"Reset all
  tutorials"** lives **at the column's bottom, always in view**; a long list scrolls
  above it (no switch with two states, no menu at all). The
  column, "Tutorials", lists the tips
  **grouped by place** (Home, Device view, Editing); unseen ones carry a small sky blue dot (to try). Opening one
  shows a short **summary** of its topic (its own text, what the thing is, not the tip's "do this here"), its Live
  edit line, then **"Show me in context"**, which replays the real tip. When its thing isn't on screen, "Show me in
  context" is grayed with where to go ("Open a device with a zone to see it"): a fail-safe (users mostly ask
  about what they're doing). The open tip has the **sky blue outline**. The app keeps
  its own icons and buttons. The column never blocks the app: views change with a tutorial open.
  To adjust in testing.
  **"Used by N" lists on hover**: every "used by N" (macros, axis presets, a zone's conditions,
  later merges) shows, on hover, where: one line per use, as the location bar reads it (device › input, plus "·
  mode X" when not the mode being edited), no stack detail; a faint dotted underline says it can be hovered. **No
  jump** on a click (you'd end up on another device while editing a macro; to see again in testing). **Built**: the axis, LED and macro presets' "used by N" (the linked line and each Load preset line) and a zone's "used by N conditions"; the uses in the profile shown, one line per place (two uses in one stack: one line, "(×2)"), up to 16 lines, more: 15 then "… and N more"; then "Also in the profiles:" and the other profiles using it, by name only, one per line.
  **Hints have a light sky blue outline** (`#85b7eb`: all in grays, the GUI is harder and less
  fun to read): hover lists, the "where it comes from" hovers and the hint texts; not tutorial tips (their own
  look), not buttons. Built on every hover hint; the
  hint lines written in a window (the key editor's "A key or a combination…") stay plain text for now.
  To adjust in the final look pass with the rest of the GUI's styling.
  **A selected option is a lighter gray**: every selected choice, the picked profile, selected text (the theme's
  `SELECTED`).
  **A hint with a title**: the title in gray, the text on the next line in white (the merged
  stack's "?": "Merged with …", then what it means; `Hint::titled_hint`). **Dialogs too**: the title in gray, the
  text in white, the outline carrying the level (yellow for a question that warns).
  **Faint or own values**: a value that **follows a default** (the app's
  settings, a preset, a parent mode) shows **faint**; a value set **here** shows normal. Changing the default
  changes only the faint ones, so hand-tuned values never move behind the user's back. Everywhere it applies
  (macro timings, the axis editor's setup lines, a zone's let-go margin, …), with **one tutorial** tip the first
  time a faint value shows: what faint means and how to make it your own. Built: the "faint" tip in the Editing group, on the macro editor's first faint time (the only faint values so far). **Back to default**: right-click the
  value, "Back to default" (the menu that has Disable / Delete); typing the default's number keeps it the user's own
  (it may be meant).
  **Opening an editor never changes a saved file by itself** (from the macro editor
  clamping a hand-written 5 ms wait to 10 ms): a value the GUI can't set (out of its range, a form it doesn't offer)
  shows as it is and stays as it is until the user changes it. The waits' ranges are checked at load
  (such a wait refuses the profile), so this is for what load still lets through.
- **Each editor's help: a guided walk** (the curve
  editor is quite complex from the outside). For the curve editor first, then the zone, conditions, the mode tree and the LED canvas (point 6; no walk
  for the button action, key and macro editors: what you see is what you get):
  1. **No starting points**:
     the curve editor's own Straight,
     Soft center (its softness) and Points are the choices; the help explains them.
  2. **A guided walk**: the tip system's tips in a row ("1 of 4"), each on one part of the editor, **the editor's own
     options first, the hand tools last** (Points, where the confusion most likely comes from); in the curve editor
     **the user's own stick moves the dot on the curve** while they read (there already: the editor's dot).
     **No way out**: kept short (4 tips at most), with a
     **"Back"** beside "Next" (the last: "Got it"). Starts at the next open of each editor for testers already in, once.
     **Replayed from the editor's own "?", at the bottom before "Done"**.
     **The same for every editor**: its walk's "?" sits before
     its "Done". **The curve editor's walk**: (1) **Linear
     and Soft center**: the stick as it is, or finer near the middle with its softness under it; move your stick, the
     dot shows what the game gets; most people stop here; (2) **the rest**: deadzone, range, invert; (3) **the graph by
     hand (Points), last, as a last resort**;
     (4) the "?" that shows it again. **As built**:
     `tutorial::WALKS` and `Walk`, apart from the tips in a row and from the chain: while its editor is open and it
     isn't seen, it shows before any tip, whatever the chain; the rest shaded and taking every click, the step's spot
     lit (each step's spot falls back to the whole editor, so it always shows), "1 of 4", "Back" from the second,
     "Next", "Got it" last (seen for good, no checkbox). Hidden under the editor's own menus and dialogs, kept at its
     step; the editor closed mid-walk, it starts over. No "Works while On" line.
  3. **The guide describes it**, an editor's page each; what a walk can't hold (four tips) goes there, a walk's last
     tip linking to it (conditions on several levels, below).
  4. **Short silent clips: postponed**. No recorder exists (synthetic
     clicks don't reach the egui window); a way for then: a hidden demo mode driven by a script (the pointer
     from egui's raw input, the stick replayed from `record`'s CSV, the frames grabbed by the app itself).
  5. **Narrated videos at release, not before** (the screens still move): **English only, on YouTube**, subtitles
     from our own script (pasted as a transcript, YouTube times it; its automatic captions garble vJoy and HidHide),
     YouTube's automatic translation for the other languages.
  6. **Which screens, and each walk**. **The line**:
     **inside SideStick, a walk; outside it** (vJoy, HidHide, Windows), **"show, then do"** (the doctor,
     "Onboarding made strict"). **Replayed** from the tutorial library ("Show me in context"); **a walk gets a "?" of
     its own wherever its screen hides the library** (else the user has to leave the view completely): the
     editors (the curve, conditions) and the LED canvas; the zone and "Modes on the actions page" sit on the device view, the footer's
     "?" reaches the library (a replay with no zone on screen: one line, "Open an axis with a zone to see this walk",
     nothing waiting). Four tips at most, each walk. **When a walk starts**:
     **the first time its screen shows what it explains**, once each; **never
     while On, and only once the user clicks into that view** (not at launch, before anything is touched). The steps,
     adjusted while building:
     - **The zone**, at the first zone shown, **on its bar in the stack** (where a zone is met: "+ Add → Zone" puts it
       there, no panel): (1) a slice of the axis acting as a button, its actions
       running while the stick is in it (throttle past 80 %: afterburner); move your stick, the zone lights;
       (2) its actions, any button's (held, click, toggle, a key, a mode switch…); (3) its edges by hand: drag an
       end, drag the middle to move it, double-click a value to type it, arrows nudge by 1 %; (4) the rest in its
       panel (a double-click on its heading): its name, its conditions, the let-go margin.
     - **Conditions**, at the editor's first open: (1) the header names what it's on (this action, zone, whole
       input), which works only while the conditions are true; (2) adding one: Ctrl + press a button on your device;
       Ctrl + moving an axis offers its zones or "Add a zone here"; (3) held, not held, ALL / ANY, the "Now:" line
       live (press your button, watch it change); (4) "For conditions on several levels, see the guide", a link: **the
       guide's page** details the three levels (a whole input, a zone, an action, all "and") and a worked case, words
       and a picture.
     - **The modes: two walks** (one walk whose last tip
       opened the tree editor only to point at "LED layer" was confusing; they start from the
       basics: a new user doesn't know what a mode is). Words as drafted:
       - **"Modes, the tree"**, the first time the **mode tree editor** opens (the actions page's
         gear), whether or not a mode exists yet; its own "?" before Done (the editor is an overlay):
         (1) on Default: "This is where your pre-map went and where most of your setup lives. A mode lets the same
         input do something else in a context you choose. For example, one trigger fires your guns by default and
         launches a missile after you press Master Arm."; (2) on the "+" buttons: "**+** beside a mode adds a sibling
         and **+** below it adds a child. Drag a mode onto another to make it that mode's child. A child mode inherits
         everything from its parent: you change only what you need. A sibling is a different set of changes at the
         same level." (inherits, not "a copy"); (3) on the side panel: "Here are the mode's name, color and
         start mode. In game, a **Mode switch** action on a button or a zone switches modes. You set it on the
         actions page."; (4) on "LED layer", **lit, nothing opened for the user**: "Each mode can also rearrange your
         LEDs (when we know your device): they light up for what your inputs do and show at a glance which mode
         you're in." Shown even with no LED device. **A device of the profile whose LEDs we can't drive yet** adds a
         line naming it: "We don't know the LEDs of {devices} yet. **Send us a report** and we'll add them." (opens
         "Send a report…"); a device known to have none isn't named; all known, no line (long names, to watch).
       - **"LEDs in a mode"** (below) follows when the user clicks "LED layer": its own trigger, unchanged.
       - **"Modes on the actions page"**, the first time the device view shows a profile with **two modes or more**,
         once clicked into (so a mode made and the editor never closed waits; a profile that already has modes, an
         import, or the editor opened from home all meet it there). **The view switches to the newest mode** (through
         Default nothing is grayed, nothing to point at): (1) picking a mode shows the profile through it: everything
         is inherited here, **the grayed stacks and their color line naming the mode they come from**;
         (2) on an inherited stack, its three buttons shown without
         a hover: **"Edit anyway"** takes you to the mode where the stack actually lives (a change there changes it
         and every mode inheriting it; the emphasis), **"Copy stack"** and **"New stack"** make it this mode's
         own; **it stands in for a tip on the first hover**; (3) **a real-looking demo**: the walk picks a button with an inherited stack, gives it a new
         stack here with one action, the card points at it (bright, its color line this mode's, the parent keeping its
         version), and it goes when the card goes. **A preview only**: drawn from a
         copy, never saved, sent to the engine nor put in the undo list, so a crash or a quit mid-walk leaves the
         profile untouched (a real edit undone by Ctrl+Z might not); no such button: the tip's words alone;
         (4) "A **Mode switch** action on a button or a zone switches modes in game. A zone counts as a button here.
         The gear opens the tree editor again." Temporary modes and toggles: the guide.
       **A new or changed walk counts as unseen**: its seen mark is keyed by the walk's version, so a redone walk shows once more, also to
       whoever saw the old one.
     - **"After the pre-map"** (without it nothing says the pre-map
       isn't fixed, that every vJoy output can be changed at will). **On the actions page**, not in the pre-map
       dialog (there, nothing is mapped yet to point at): the first time an actions page opens once the pre-map is
       applied, once clicked into, never while On; **before the device view's other walks** (the zone's, the modes'). Its
       message, short: **this is what we've done, but you can do whatever you want**. Three tips:
       (1) on an axis's output ("vJoy 1 X", already a click): "The pre-map wrote this: your X drives
       vJoy 1's X. It's a starting point, not a rule. **Click the output** to send it to another axis or another vJoy
       device."; (2) on a button's line: "The same for buttons: **double-click** the line to press another vJoy button,
       a key or a mouse button, or to switch modes."; (3) no spot (the whole page): "To move a whole device to another
       vJoy device, open **Pre-map** again on home. Its setup goes with it: curves, zones and modes." A device with no
       axis or no button: its tip is skipped. **It stands in for tips on a first axis and
       a first button action.**
       The chain's tip on the Pre-map button ends "It's a starting point: you'll change it on each device's actions
       page."
       **As built**: the page shows one input's stack at a time, so **the walk
       moves the view** (as "Modes on the actions page" does): to Default first, where the pre-map writes, then its first
       tip to the device's first axis on a vJoy axis there, its second to its first button on a vJoy button (a merged,
       gone or ignored input is never picked); the third leaves the view where it is. A skipped tip
       leaves no gap: the count says "1 of 2". **A device with nothing on vJoy shows no walk** (its last tip alone would
       point at nothing); it waits for a device that has some. Tip 1 names the real axis and output ("your X axis drives
       vJoy 1 X"). Tip 2's words: "…a key or a mouse button. It can switch modes too."
     - **The LED canvas** ("Set up LEDs" on a device's card), at its first open, **three tips** (the layers aren't the
       setup's: the setup comes first, modes later): (1) your device's LEDs on a canvas, each dragged to where it
       sits; "Find my LEDs" tells them apart; (2) names and groups (a group, "Gear", lit together); (3) its "?". Here the
       hand tools come first: nothing else makes sense before the LEDs are placed.
     - **"LEDs in a mode"**, at the first open of a mode's "LED layer": (1) "Here you
       can redefine all or part of your LEDs as a base for each mode. Colors set here show only in {mode} and the modes
       below it."; (2) the gray line under a color: "set here" or "from Default"; (3) what wins: the
       device's resting color, then the mode's colors, then an LED action, or a condition's light while it holds, the
       app's own signals over everything (adjusted in testing if it doesn't feel right); (4) lighting an LED from a button is an action in its stack.
     **As built**: one walk state for all seven
     (`tutorial::due`, `Walk`), a screen's walk winning by what is on top: the LED canvas, then the conditions editor
     over the action editor under it, then the device view's (the zone's first, then the modes', each at a click of its
     own: the click that started one is forgotten when it ends). An editor's walk shows Off and On (it opens on a
     click); the view's only Off, once clicked into. The zone walk stands in for a zone tip. The tutorials
     column has a "Walks" group, all seven, "Show me in context" lit while its screen is up (else its "where" line). The
     LED canvas's "?" sits before Done in the setup and in a mode's layer (each its own walk). Conditions' last tip doesn't name the guide (it has no conditions page yet): a link goes in once it does.
     **The two mode walks, as built**: "Modes, the tree" is the tree
     editor's walk (on home or the actions page, Off and On, as every editor's), its "?" before Done; its second tip
     points at the selected mode with its "+" buttons (Default selected at the open: only its child "+", the words say
     both); its last tip lights "LED layer" with no hole in the shade; the devices of the profile whose model the doctor
     found with LEDs we don't know (a flag on the card, `leds_unknown`) are named, "Send us a report" opening the report's
     dialog over the walk. "Modes on the actions page" takes the view to the newest mode (the highest hidden ID) and an
     inherited input there (a button first, else any; none: the view stays, the words alone), keeps the three buttons up
     at its second tip (lit with the whole stack, its grayed lines readable, as the third tip's box), and at its third draws the **preview** (`mode_walk::preview`: the inherited stack's first action
     as this mode's own new stack, drawn with editing off through a scratch view state, its commands dropped, under a
     shade taking every click). The look stays where the walk left it. A walk's "Got it" is kept by `tutorial::seen_key`:
     its name at version 1, `name@v` after (the walks already seen stay seen).
  **What confused a tester: the handling**: told there's plenty to do in the curve editor,
  they opened it and at once dragged points instead of using the options. **The soft way**: on an
  editor's first open, **its guided walk starts before anything can be grabbed** (a tip dims the rest), the options
  first, the hand tools last. **And the firm way too**:
  **the graph only shows in Linear and Soft center**
  (a drag does nothing); its points are edited after a click on **"Edit points"** (the curve line's third choice,
  today's Points), which starts from the curve as it is (Soft center's shape kept, nothing jumps). Once in Points, the
  graph is free. Nothing is left to drag by mistake.
- **Control the narrative before handing over the tool** (from a tester's session: they act first and read after,
  in HidHide as in the curve editor). **A design rule for every screen a user meets for the first time**: the app
  tells the story first (the walk, a "show, then do" screen), the recommended path is the most visible thing on it,
  the free-form tools come last. Strict on the first meeting only: afterwards the user is free (the user decides).
  Each new screen's design says what its first meeting looks like.
- **Base design reference**: `docs/gui/tutorial.html` is the GUI's base design (layout,
  outlines, color trail, layer line, tutorial overlay); new screens start from its look.
- **The LED canvas** (it answers "LEDs, open", below):
  1. A real canvas with snapping (not stacked lines): each LED is a rounded square (fits the GUI, matches most
     physical LED buttons), which the user moves around and groups, arbitrarily: the user's own mental picture.
  2. **Finding the LEDs**: a
     Virpil device has up to 54 LED addresses (addon 4, onboard 20, slave 20, extra 10) and doesn't say which are
     real: a WarBRD has 2, an MT-50CM3 about 4, a throttle by far the most. And with 4 levels per channel the
     eye tells 7 or 8 colors apart, not 20. So:
     - **"Find my LEDs" walks the addresses 7 at a time**, in 7 clear colors (red, green, blue, yellow, cyan,
       magenta, white), the canvas showing the same 7 squares; the user drags the ones that lit into place, then
       "Next"; "Previous" goes back a page for one missed, always shown, dimmed on the first. The rest of the device stays off meanwhile; the end gives the LEDs back (point 9).
     - Addresses never placed wait in a **"Not placed" tray**, closed, off the canvas; a first open shows the
       canvas empty with the tray and the Find button.
     - A click on a square blinks that LED on the device for 6 s, by itself (nothing to switch off, no status
       shown).
  3. **The layout belongs to the device, groups too, a profile may copy them**:
     where each LED sits and its name are physical
     facts, the same in every game, so they're the device's (in the bindings file: `[[device.led]]`), set once in
     the device's setup with Find my LEDs; no copy per profile, no "Copy LED layout from…". **Groups are the
     device's too** (`[[device.led_group]]`), shared by every profile: lazy by default. A profile that needs other
     groups for its game makes **its own copy of that device's groups** ("Make this profile's own copy") and edits
     it; **all or nothing per device**, never a mix, and "Use the device's groups" goes back (asked first when the
     copy has groups the device hasn't: what goes with them, Ctrl+Z). As presets: shared by default, a copy when a
     game needs its own. No LED library to maintain for positions (a brand's module ("LED control", Brands) is
     only about how to talk to a device, not where its LEDs sit; no list of which addresses are real either: "The
     doctor" point 9, step 4). The layout is the same in every mode (no place
     per mode): moving, naming and grouping work from any layer.
  4. **An LED has a name**: "Gear", given on the canvas, kept in the layout; its address
     (`onboard:7`) in gray beside it. The stack shows the name. Unnamed, its square shows a short address that fits
     its cell (full ones ran into each other): an onboard LED its number ("7"), another board its
     name and number ("slave 9"); the Not placed tray keeps the full address.
  5. **Groups**: Ctrl+click or a box dragged on the empty
     canvas selects several LEDs, "Group" makes them a named group (a dashed frame, roomy enough for the labels under its bottom row). An LED is in one group at
     most, groups aren't nested, a group moves with its LEDs. A group is **a target like an LED**: a mode's color
     on a group paints each of its LEDs, and an LED action in a stack takes an LED or a group. **An LED's own
     setting beats its group's** in a layer (the LED's own color over the group's). Between actions, **the game beats a press
     (a state that's on, a zone its value is in), a pressed one beats a released one, then own beats group**:
     its own action pressed, its
     group's pressed, its own released (its `off`), its group's released; then the usual order (the last live
     action wins, C10). Master Arm held lights group Weapons red, Fire included; Fire pressed shows its own white. The
     engine reads groups by device and ID, the name only shown: a group edited or renamed updates every action and
     layer that uses it, nothing breaks. Where a group lives: point 3. Deleting a device's group asks first with
     what uses it in every profile ("2 LED actions, in 3 profiles"), as for presets. Cross-device groups: not for
     now; an LED action's list of targets (point 14) covers most of it.
  6. **The layers** in the canvas's mode column: the profile's modes as in the device view. **The device's own
     colors** (its baseline, DESIGN.md "LED control", `led baseline`), shared by every profile, are set in the
     device's setup ("Set up LEDs" on its card), with its places, names and groups.
     Through the mode lens a color from a layer below shows
     muted, with where it comes from ("from Default", "from the device's setup"); a color set here full. The
     location bar names the profile edited ("LED G11 test › Combat › WarBRD › LEDs": it may not be the one running).
     **Inheritance as for stacks**: an
     LED this mode says nothing about shows what the mode under it has, its colors or its stacks' LED actions.
     **A live button keeps its LED over a mode's color**: the
     gear button still works in Combat, so its light wins and Combat's purple shows only where no button uses the
     LED; to change the gear LED in Combat, give Combat its own stack for the gear button. The canvas says so: a
     small mark on a square a live button uses in this mode, and the panel's line "Shown by the Gear button here".
  7. **The color picker**: the 10 named colors (`off` one of them), each at 3 brightness
     levels; orange and purple at 2 only (Virpil's 4 levels per channel make their dimmest plain red and blue).
     No `#RRGGBB` in the GUI (hand-written profiles keep it).
  8. No blink setting on the canvas: blinking is set in the action stack. (The engine's
     `blink_ms` on a mode's `leds` stays, for profiles written by hand; the GUI doesn't offer it.)
  9. **Who writes to the device** (engine internals): one LED writer, the LED thread, never two.
     It runs while On; the canvas starts it while Off too (the blink, Find my LEDs). While On, a blink
     sits over the engine's color for its 6 s, then gives it back; while Off, once nothing blinks, Virpil's own
     colors come back (G1).
  10. **Layout of the screen** (a concept sketch, not what we build):
     **opened by "Set up LEDs" on a device's card**,
     **global for now**:
     no mode, the devices with LEDs in the left column; a mode's colors (point 15) bring the modes back, through the
     mode tree editor's "LED layer". One canvas per device, a dotted snap grid, groups as named dashed frames, the
     location bar "VMAX throttle › LEDs" in the device's color. The side panel for the selected LED: its name,
     its group, a color square with its name and a smaller, grayer second line saying where it's set ("set
     here" / "from Default"), close together like a card's name / subtext; the current mode isn't repeated. The
     header: "← Home" and "Find my LEDs", the latter outlined in the hints' sky blue.
  11. **Sequences and app signals**:
     - LED sequences (timed steps, the gear light): point 16.
     - **App signals**, a top layer over everything: while a signal lasts, its
       pattern shows on all of a device's LEDs or a group, then the LEDs go back to what they showed. First
       signal: **axes held** (Ctrl+Shift+A), all LEDs orange, slow blink. How and where: point 17. Later: red flags
       (a device dropping). A slow blink is the pulse; breathing is a luxury we don't need.
  12. **Performance**: (1) not on every update: the layout is read at load, a
     group resolved to its LEDs at load, a mode's colors worked out at a mode change as today; the own-beats-group
     rule is a per-LED pick among a stack's LED actions, already per update, its cost in the benchmark (groups in
     the LED profiles). (2) No wait on the hot path: the ~3 ms writes stay on the LED thread, which gets the LED
     list only when it changed and sends one report per board, whatever the number of LED actions. (3) The budget
     doesn't change.
  13. **As built, the canvas** (engine internals):
     - The devices listed: the profile's devices with Virpil's USB vendor ID (no USB scan for the view), each with
       its 54 addresses. One canvas per device; the mode column picks the layer only (the layout is the same in
       every mode, point 3).
     - **The cover**: what the canvas shows on the devices (Find my LEDs' page, a click's blink) is one list, sent
       whole when it changes; the GUI times the 6 s itself. The controller hands it to the one writer: while Off an
       LED thread of its own, started bare (no baseline: Off shows Virpil's colors) at the first cover and dropped
       when the canvas closes (the LEDs handed back); while On the engine's, which reads the cover once per update
       (a pointer load) and shows it over its outputs (G10). Switching on drops the controller's thread first.
     - An LED the cover leaves that nothing else drives gets Virpil's own color back: the thread resets that
       device and sends the rest again (a Virpil device can't hand back one LED alone).
     - **Where groups live** (point 3): a device's groups in the bindings, IDs counted per device (`next_group`);
       a profile's copy in the profile (`[[led_group]]`, `own_led_groups = [device, …]`), with the profile's IDs and
       `copied_from` (the device group each came from). A profile without a copy gets the device's groups **mounted
       at load**, in memory only (as presets), never written to it; so the engine finds every group in the profile,
       by device and ID, and nothing changes on its update path. Making a copy moves the profile's actions and
       colors onto the copy's IDs; going back moves them onto the groups they came from, in one pass. A group
       target in a profile file names its device (`{ device = …, group = "g3" }`): the group may be the device's.
     - Edits: `LedCommand` (place, name, group, leave a group, rename, delete with what uses it (G8), the copy
       switch). Place and name: the device's; group edits: the profile's copy if it has one, else the device's (a
       device group deleted takes what uses it in every profile without a copy, each saved as its own edit). An
       LED leaving a group: a group left empty that nothing uses goes; a used one stays, empty. Two LEDs on one spot
       are refused (the drop snaps back).
     - **The canvas's own Ctrl+Z** while it's open: its edits in order, the device's (the bindings and the profiles
       edited with them) and the profile's (its own history). Closed, Ctrl+Z is the profile's as before.
     - Performance: nothing on the update but the cover's pointer load; groups mounted at load and when the
       bindings change; the canvas's writes stay on the LED thread.
  14. **The LED setup, the device's, and where it's edited**:
     - **The LED setup is the device's and is made only there**: which addresses are real LEDs (Find my LEDs),
       their places and names, the device's base groups. It's part of the doctor's setup findings ("LEDs to set up") at first use and for a
       new device; "Set up LEDs" on the device's card opens it any time. **"This device has no LEDs"** is a setup
       answer (a rudder: a Virpil device always claims 54 addresses, so only the user can say): it counts as done,
       and that device no longer shows anywhere LEDs are edited.
     - **No LED setup yet**: a **yellow** warning on the device's card ("LEDs not set up yet"), until done; not listed
       in the profile's findings (it doesn't stop anyone using SideStick, only the lights). LED
       actions still light their addresses. As built: "set up" = an LED placed or named on
       its canvas, or "This device has no LEDs" (`no_leds = true` in the bindings). The
       card's "Set up LEDs" is where it's made too; "This device has no LEDs" is a button
       in the canvas's header, taken back there ("It has LEDs after all"), with the canvas's Ctrl+Z.
     - **The mode tree editor's "LED layer"** opens the canvas for a profile: a mode's colors, the profile's own
       copy of a device's groups (make it, edit it, go back). Places and names can't be changed there (the device's
       setup). Only devices with an LED setup can be edited; a device without one shows grayed with the yellow
       warning; a device with no LEDs isn't listed.
     - **An LED action is one per stack, its lines each with their own targets**.
       A global color mapping stays the
       job of the mode's LED canvas, not the stack. The ranks (point 5) apply per LED as before.
     - **A group that isn't there** (G11): an LED action or a mode's color naming a device group this PC's device
       doesn't have (a profile from another PC, a bindings file redone, a group deleted while that profile didn't
       load) is an **orange** finding in the profile's list, a link to it ("Throttle · Button 5: LED group
       "Weapons" isn't on this device"); Switch on isn't refused (overwatch). The export (IDEAS.md) prevents most of
       them later. As built: the group's name isn't known on this PC (the profile names it by ID), so the finding
       lists the places, each stack a link ("Throttle · Button 5"), then each mode whose colors name one; only
       for a device in this PC's bindings (else it's "device missing").
  15. **As built, colors per layer**:
     - **"LED layer"** in the mode tree editor opens the canvas through that mode (the device view looks through it,
       not following the engine); the tree editor stays under it. The left column: the modes as in the device view,
       then the devices set up (the others grayed, "Set up LEDs" opening that device's setup with "← Back"),
       not the ones with no LEDs. Places and names read-only; the profile's own copy of the groups is made, edited
       and dropped here; group edits carry where they go (`copy`): **"Set up LEDs" edits only the device's groups**.
     - **"Set up LEDs"** also sets the device's own colors (its baseline: an LED's, a device group's), the setup
       showing them on the squares (point 6).
     - The picker: the 10 colors, a row per brightness, "Clear" (nothing set here, what's under shows). Several LEDs
       selected: each gets its own color. A blink or a sequence written by hand shows its first color and says so;
       a color picked replaces it.
     - A square: full when set here, muted when from below, near black for `off`, empty when nothing is set (the
       device's built-in color). The live mark: a small blue dot, a button whose enabled LED action drives that LED
       through the mode's lens; "Shown by Button 5 here", or "while held" for an action without `off`.
     - While On: a mode's colors are a profile edit (live as any); the device's own colors reach the LED thread at
       once (the new baseline handed over, an LED it no longer lists handed back to Virpil's color).
     - **One place works out the stacks in charge for the zones and the mode colors**: with the zones working them out
       apart, the mode colors never changed after Switch on in a profile with zones.
     - Performance: nothing new on the update path but a pointer load (the new baseline); the lens for the canvas
       is worked out with the view, not by the engine.
  16. **The stack's LED action** (sketch `docs/gui/led-action-editor.html`):
     - **One per stack, a zone counting as a stack**, **at the bottom of the stack, above the mode switch** (the
       mode switch stays the last line). Offered in a button's and a
       zone's "+ Add", **not an axis's**: an axis lights an LED through a zone (the gear on a lever axis: a zone
       for down, one for up).
     - **A small macro for LEDs**: a list of lines, top to bottom, **each line its own targets**
       (LEDs and groups, any device) and what they show (a color from the picker, point 7, or a blink, slow
       or fast, each with its length on this PC ("Slow 1 s"), its second half what's under: a lower action's color, the mode's, the device's own, else off). Lines with no wait between them happen at once; a **wait**
       line moves time on. **Every line lasts until the end of the first wait after it, then the LED shows what's
       under** (the mode's color, else the device's own, as a blink's second half); **a line with no wait after it
       stays**: what comes after the last wait stays (for every line, not only a blink:
       else the gear's lone LED would keep blinking forever once the group turned green). A color then a
       wait is a flash; a color meant to stay goes after the last wait. Example: "Gear: blink red
       fast; wait 4 s; Gear green; wait 6 s": the gear blinks red 4 s, shows green 6 s, then the mode's color. A
       later line naming that LED before the wait ends wins, as always. To blink on after a wait, the blink line
       is repeated after it. Built from the macro editor's parts
       (point 9 of "The stack editor": the header, the steps list, the footer "On
       Button 5: …").
       Example: Gear blink red fast; wait 4 s; Weapons red; Gear green (Weapons and Gear stay, after the last wait).
     - **An LED on its own line beats its group's line** in the same action (G7's "own beats group"), for the whole
       action: Fire white over Weapons red, on one button, and still white when a later line turns Weapons green
       (so a group can be lit in one color, with a blink or another color for a subset).
     - **Targets are picked on a small canvas**: a click on a line's chip opens the device's canvas (read-only:
       placed LEDs, groups as frames), a device switcher starting on the input's device. A group picked shows its
       LEDs as included, not pickable alone in that line. Devices without an LED setup grayed with "Set up its
       LEDs" (G12), devices with "no LEDs" not shown.
     - **Not a toggle: "On each press" or "While held"**, a choice on the "Press" card (following
       the stack's input alone, a quick press of a push button would cut the gear's
       sequence short). **On each press** (the default for a new one, except on a game's state: **While held**, or a
       key lit by "gear down" would stay lit once the gear is up): a press plays the list from its start to its
       end, released or not, its last look staying until the next press, which plays it again. **While held**: it
       follows the button (the zone entered), released: **what's under** (the mode's colors, the device's own);
       a switch that stays on (Master Arm on a latch) needs it. No short / long press of its own. No `off` list
       (an `off` there is more a user's mistake). File: `on_press = true` (absent: while held, as every
       hand-written profile before); a preset holds it too. **Its last look stays for good**, until the next press:
       no mode color, no other button's release shows on
       that LED meanwhile, as the gear in game: down on one button (or a zone), it blinks and goes green, and stays
       green until gear up is pressed.
     - **Toggle**, its own (the gear on a momentary button, a toggle key in the game): two cards,
       **"Press"** (always there) and **"Press again"** under it, grayed until its checkbox is ticked; ticked,
       each press plays the other list (the gear: blink red 4 s → green, then blink red 4 s → off). A vJoy toggle on
       the same button stays in step (the same presses, the same start; a profile switch resets both, O11), unless
       one of them has a condition the other hasn't: a press while it's false flips only the other (accepted). Before the first press "Press again"'s last line shows, as an `off_sequence` today (a start doesn't
       play "gear going up"). The wording "Press" / "Press again".
     - **An input already pressed at a start shows its list's end at once** (the gear lever already down at Switch on shows green, no "blink red 4 s"): an LED action whose input is
       pressed, or whose zone the axis is in, at a start shows the last look of its list, "On each press" and
       "While held" alike (the same rule as "Press again"'s end before the first press, extended to an input
       already held). The next real press plays the list in full. **A start**: Switch on, a profile switch (the
       game in front), a live edit taken by the engine while On, an input device back after it was gone (its
       inputs come back pressed: not a press), and **a mode entered while the input is held**.
       **A toggle held at a start**: the LED
       follows what the vJoy toggle on the same button does at that start (counted as its first press: "Press"'s
       end; not counted: "Press again"'s), so the two never disagree. Worked out once at the start, nothing per
       update.
     - Invert: not in the GUI (no use case); hand-written profiles keep it.
     - **Presets as curve presets, PC-wide**:
       an LED action is its button's own by default, no name (most are one-offs); **"Save as
       preset"** names and shares it, **"Load preset"** picks one, in any profile; a preset is linked ("used by 3
       buttons in 2 profiles"), "Detach" makes it the button's own again. A preset holds both lists and the toggle
       tick; the conditions stay the button's. As for curves ("Axis presets"): editing it changes every button using
       it, in every profile; **renaming**: every link follows, in every profile; **deleting** asks over every profile,
       each button keeps its steps as its own copy marked "copied from deleted preset" (nothing changes on the
       device), the file goes to `deleted\` and a link to it still loads from there. **Only the device's own LEDs and
       groups** (from "Set up LEDs", PC-wide too): a profile with its own copy of a device's groups gets the preset's
       groups as its copies (each copy knows the device group it came from); a group of the copy alone can't go in a
       preset. **A preset missing at load** (a profile from another PC, a file removed by hand): that button's LEDs
       stay dark, an orange finding, Switch on not refused (LEDs are an extra, G12), unlike a
       missing curve.
       **As built**: one file per preset in the presets folder's `leds\` (its own `deleted\`), read
       with the curve presets; a button links by ID (`led_preset = { id = "…", name = "Gear" }`), its lists and toggle a copy mounted at
       load as a curve's setup; a deleted one's copy marked `was_preset`.
     - **"Show on the device"** (▶), **one on each card** (two lists, two plays): plays that
       list on its LEDs once, through the cover (point 13), Off and On alike (G10): no going back and forth to tweak.
       "Press again"'s is grayed with its card until the toggle is ticked.
     - The footer follows the choice: "On Button 5: plays on each press · its last look stays until the next press",
       "plays while held · released: what's under", or "toggle" when ticked.
     - In the stack: one card, "LEDs" (with the preset's name when it is one, plus "· toggle"), a swatch per
       list's last colors.
     - **In the editor**: a linked button's steps are edited **as a
       curve's** (grayed; "Edit for all N buttons" edits the preset, every profile following, with the editor's own
       Ctrl+Z until it closes; "Detach"); "Show on the device" plays the list, its **last look staying 3 s**, then
       the LEDs go back; a blink's dark half is said in **a hint on Slow / Fast** ("its dark half shows what's
       under"), nothing on the line; **each step dragged by any empty part** (a right
       click: Move up, Move down, Delete). **Its look**:
       the macro editor's rows (no card per step, lit on hover, 🗑 on hover, the last line
       with targets' 🗑 grayed with why), "Add LEDs" and "Add wait" under the list, each list in
       a card of the window's grey, outlined sky blue when it plays ("Press", "Press again" when ticked); the style
       guide's "Steps list".
     - **As built**:
       - "+ Add → LED" (a button's and a zone's stack; in an axis's zone submenu grayed "+ Add to zone" as the other
         kinds) starts on "This key" where the input has a light of its own (a Loupedeck's touch key or round button), else on
         its device's top-left placed LED (a zone: its axis's device), else on the first device set up's, green, "On each press" (on a game's state, "While held"); its editor opens at once, Cancel takes it out. Grayed with a word when the
         stack has one already or no device has its LEDs set up.
       - The editor sits in the action editors' overlay (`led_action_editor.rs`), its pure parts in `led_steps.rs`,
         the steps list in `steps_list.rs` (the macro editor kept its own, `macro_steps.rs`, for its groups). A line's chips open the small
         canvas **under the line** (the device switcher, its placed LEDs, its groups as frames, read-only), its look
         opens the picker there too. A line keeps one target at least; the last line with targets can't go. Unticking
         "Press again" keeps its lines aside until the editor closes (ticked again, they're back); a first "Press
         again" starts empty: what's under shows.
       - "Show on the device" sends the list worked out per LED (`eval::led_preview`, the engine's plan; an LED
         first named after a wait dark until then) as one cover, and hands the LEDs back after its last change + 3 s
         or when the editor closes.
       - LED presets in the app (`home.rs`, `presets.rs`): Save as (its file, the action linked, one Ctrl+Z), Edit
         for all (the file, every profile using it read again), rename, delete (each button's marked copy, the file
         to `presets\leds\deleted\`). A device group deleted rewrites the presets naming it (`forget_group`; one naming
         nothing goes to `deleted\`); preset files stay outside the canvas's Ctrl+Z, as curve presets'.
       - A preset missing: an orange finding (`go::missing_led_presets`, each place a link) and its orange line
         under the card; a copy left by a deleted one: the orange "copied from deleted preset", until its editor opens.
       - Performance: "On each press" is one more flag on the button's state, per action as the toggle; nothing else
         on the update path.
     - **The engine**: at load each list becomes one plan per LED it
       names (Gear: blink red 4 s → green; Weapons: red), so the engine and the LED thread play what they already
       play, nothing new on the update path; toggle's "Press again" list is today's `off` while toggled off. **An LED
       first named after a wait** isn't claimed until then:
       the engine leaves it to what's under and wakes at that time (`next_change`, as pulses and
       macros), then its sequence starts there. The file format: `leds = [{ targets = [...], color = …, blink =
       "fast" }, { wait_ms = 4000 }, …]`, `leds_off = [...]` with `toggle = true`; today's `led`, `group`, `targets`
       and `off` forms still read, as one step. Several LED actions
       in one stack, from a hand-written profile: still played; the GUI shows them and offers one (G13, parked).
     - Performance: (1) per update, unchanged: the per-LED pick as today, the lines worked out
       at load; the benchmark gets actions with several lines and targets. (2) No new wait or thread. (3) The budget
       doesn't change.
  17. **App signals**:
     - **A signal is a built-in LED preset**: the app's default until the user edits it, one file then (no file: the
       default; the install stays the .exe alone). **"Reset to default"** drops the file. One feature for
       every signal to come (a device dropping, Off / On, … : IDEAS.md).
     - **Edited in the LED action's editor, trimmed** (point 16): its steps list, targets, colors, blinks, waits and
       "Show on the device"; no "Press again", no "On each press" / "While held" (a signal plays while it lasts),
       no Load / Save as; "Reset to default" instead.
     - **"All LEDs"**, a target of its own: every placed LED of every device with an LED setup, so a device added
       later is in it (a frozen list would miss it). Lit on the active profile's devices only, as every target of a
       signal (a device out of the active profile isn't driven). Devices without a setup get nothing (their real LEDs unknown);
       unplaced addresses get nothing. Offered in signals only for now ("All LEDs" in an LED action: IDEAS.md).
     - **A signal's blink shows what's under in its other half**, as any blink: a glance still says where the gear is. A signal over a light of nearly its own color hardly
       blinks: accepted ([G28](EDGE_CASES.md#led-control)).
     - **The first signal, "Inputs held"** (Hold inputs, Ctrl+Shift+A): by default All LEDs, medium orange, a slow
       blink, while inputs are held. With its two-note sound (Hold inputs).
     - **On top of everything**, the canvas's cover too (a tuning blink, Find my LEDs: G18). Underneath, time runs
       on (G9): when it ends, each LED shows what it would show now.
     - **Where it's set** (app-wide, not a device's): **a tab of the big overlay**, "App signals" (a list, each opening its trimmed
       editor).
     - **The engine**: the app tells the LED thread a signal starts or ends; the thread draws it over
       everything, so nothing runs on the update path and the time underneath runs for free (G9). The files: next
       to the LED presets.
     - **As built**:
       - "All LEDs" is `LedTarget::All` in the model, written `{ all = true }`; **a profile or an LED preset refuses
         it at load** until IDEAS.md's "All LEDs in any action" (one variant, so the compiler finds every place
         that must learn it then).
       - A signal's targets are the **device's own groups**, never a profile's copy (a signal is the PC's).
       - The files: `presets\signals\<key>.toml` (`inputs-held.toml`), `[signal]` with `signal = "inputs-held"` and
         its `leds`; never in Load preset. A device group deleted leaves the signals too (as G14); a signal left
         naming nothing is its default again.
       - `run` works the lines out per LED against the bindings when the signal starts (`signal::plan`: a device
         placed since is in "All LEDs") and hands them to the
         LED thread, which works out what a blink's dark half shows (`LedPlanner::cover_with`); **the thread starts for it** when none runs (no baseline, no profile driving LEDs). A
         restarted LED thread gets the signal again; an edit while it plays shows at once.
       - An LED first named after a wait stays as it was until then (the signal covers it from its time on).
       - When it ends, an LED nothing else drives goes back to the device's own colors (as the cover's).
       - "Show on the device" in its editor plays it as the signal does (dark halves dark).
       - The editor: "App signals" floats over any view (a list, the picked signal's steps list, the targets'
         "All LEDs" chip, Reset to default, Cancel and Done); changes apply at once, Cancel puts every signal back
         as it was when the window opened. No undo of its own (a short list: Cancel is enough).
     - Performance: (1) nothing per update; (2) no new thread or wait (the LED thread's own
       work, at a start and an end); (3) the budget doesn't change.
- **GUI use cases**:
  1. **First launch, or a new device: "is my setup OK, and how do I make it work?"** An easy diagnostic, ending
     on "your setup is OK, your profile works, ready to play", even when everything checks. Mostly the doctor's job.
     A checklist ticking line by line (what is checked, not a progress bar for show),
     each failed line opening its fix in plain words; no "move your sticks" proof at the
     end (the app knows it drives vJoy, Live output shows it; "The
     doctor" point 9, step 4), then a new profile and its pre-map; a new device plugged in
     offers the same check for that device (its setup findings, then its card), never forced: the user's agency, like
     the pre-map (DESIGN.md "Pre-map").
     **The check keeps watching**: the doctor's checks run quietly at each start and on each
     device change; their result is one status light in the GUI (green / orange / red); a click opens the same
     checklist, the failing line on top, even after a notification (missed, or to double-check). A red issue in
     game is a red flag. Notifications module: with notifications on and allowed, a toast in the GUI too.
     **Go / no-go for On**: refuse what can't work, allow with a warning what works partly,
     never pull the rug mid-game. (a) Blocking, On refused with the reason: vJoy missing or disabled, none of the
     profile's devices reachable. (b) Only what the active profile uses can block: an unused device, LEDs, sounds,
     a vendor tool running are warnings (devices may be on for another context). (c) A used device missing (or a
     preset missing, or a broken condition) blocks by default, with the reason; the switch still works and **asks first**, "Switch on
     anyway? These problems stay:", the list, then "Switch on anyway" or Cancel.
     **A broken condition** (C13): a condition reading something gone, a merge deleted or a
     zone deleted. Removing goes through whole (the zone and its stacks go, nothing kept half-defined) and the
     condition keeps the name it read. It reads that input **as off** (released, outside the zone), what it would
     read with its trigger off; the rest of the condition applies on that, as usual (a "not" of it is true). A device
     that's gone reads the same way (C5). Go / no-go lists
     it ("Throttle · Button 3: reads "Hard (Rudder)", gone: off until fixed"), a link to it, until it's fixed or
     deleted; never silent. **A file** naming a zone or a merge it doesn't have loads the same way, broken and listed.
     **Fixed by name**: a zone or a merge of that name again (created, renamed, a device brought
     back) and the condition reads it again, by itself. **A suggested fix** (a
     merge's zones always carry its name, "Hard (Rudder)", so deleting the merge never re-links by itself): when a
     zone exists under the gone name minus a merge's suffix ("Hard"), the broken condition's line offers **"Read Hard
     instead"**, one click, an edit (Ctrl+Z); never done without the click (C16). As built: a
     link under the broken condition's places in go / no-go (not in the questions before an edit); the suffix is
     " (…)" or " (…) N", the zone found case aside; one click repoints every condition reading the gone name. In the code: a
     condition reads `Reads::Input` or `Reads::Gone` (the name), so every reader must handle a broken one. **While On**, a change that breaks a condition behaves as if the user
     had pushed "Switch on anyway": it runs, listed, never switched off (e), and **a warning shows at once**, live.
     **A condition reading a zone that doesn't run there** (C14): the zone exists, but the stack
     defining it doesn't run in that mode (an axis merged, its own stack overridden; or a zone defined in another
     mode only). Nothing is broken, so it isn't red, but it reads off without a word: a **yellow** finding on the
     condition, "reads Hard, which doesn't run while Left brake is merged into Rudder", a link to it, in the one
     list. Nothing changed for the user: repoint the condition or leave it. Reassessed in testing. The popover shows **on home and in the device
     view**, under the switch. (d) Per device in the profile, a
     "required / optional" mark (default required): an optional device missing never blocks.
     **Missing at Switch on: a gray note, no question**:
     the Devices line says "{device}: optional, not plugged in: the rest works without it.", home's card "offline ·
     optional"; nothing asks, the tray keeps its color. **Leaving during a session stays an event**: the orange notice
     ("… offline: its inputs are released", then `device_gone` at the grace's end, as today), then the gray note.
     **Back**: picked up as today, a line in the session log.
     **Set from an "Optional" tick on the device card itself, on the counts line, just under the ⊕ / ⊖** (unticked by default; per profile: a
     device can be essential in one game and a spare in another; not in
     the card's menu; the tick says it, no "· optional" beside
     it); a tick checks the setup again at once, and a red finding turning orange is said, its toast replacing the red
     one; **the doctor's red card for a required device offline has the helper "Not
     needed for this profile?"**, which goes home and points the tick out (it changes nothing itself) (users may trip on it more than use it).
     (e) Already On: never Off by itself (it would center every axis mid-flight); the safety nets already defined
     (red flags, D15) apply.
  2. **"Where am I?"** (with a tab per device, every input and stack looks the same and it's easy to get lost).
     (a) **each device has its own color, carried everywhere** (its card, the
     borders of its inputs and stack, the location bar): subtle, and clear; (b) **no device tabs**: a strip of
     device cards on the left, all devices in view (name, where it sits, a bar moving when it's touched);
     (c) **a location bar**, mode first (how you think of a layout, even if devices come first in reality):
     "Combat › WarBRD › Button 3"; (d) three columns, devices → inputs → stack; (e) **modes shown as a tree / layer
     stack**, not a row of buttons (to sketch).
     **Inherited or defined here**, per input in the mode lens: grayed "from Base" (with a one-line summary: the
     main output and the rest of the stack without details, e.g. "← X axis: vJoy 1 X + curve + 2 buttons"),
     highlighted "overrides Base" or "only in Combat". The hover shows the chain, the winner first (how it shows a
     stack of 5-6 actions: to sketch).
  3. **Home screen: start-up and health check**: one big card per device (its picture,
     online / offline, its controls, used or not in this profile, cleared to go or needing the user), the doctor's
     checklist as those cards (a problem shown on its device's card, with its fix); profile selection, creating
     profiles, game linking and Switch On live there. A click on a card goes to editing, the device's color trail
     starting there. The GUI opens on home at start; once editing, it stays in editing unless the user asks for
     home (e.g. to edit or create another profile). The status light leads home, the problem card first. Look: a
     bit casual, not stiff or formal. Device picture: no manufacturer images
     (copyright); at first the brand's name as text in a nice typeface (no vendor logo: a trademark, it could read as an
     endorsement), the device's color and an icon of our own per device type (stick, throttle, pedals); deeper
     later (like our own sounds).
     **Layout**: cards less rounded, the device's color as a thin outline
     only; text top left, the type icon bottom right (a card without an icon still looks balanced). The same data
     on every card, in the same order: name; brand · where it sits; **online / offline · used /
     unused (· optional)** (the optional mark beside the other two); its controls (axes, buttons, LEDs); a problem's fix. An unused device is grayed (dashed outline); its
     ⊕ adds it to the profile, a click on it does nothing. Header, two lines:
     (1) profile (picker, "+ New", grayed while On: a profile is made while Off), status, **"Switch on"** (becomes "Switch off" while running); (2) linked games
     and the "Games" button (game linking). No Edit there: home and editing are two separate views, an Edit button
     on home would confuse. The edit view has the same "Switch on / off" (Views and navigation, point 4, "App
     states"). The engine state the user sees is named **Off / On** (On is live editing).
     No status word next to "Switch on"; while running, a green "in use" next to
     "Switch off". The "Games" button first on its line, then the linked games. Gamers' screens are big and nobody
     has 25 devices: use the space, roomy cards with breathing room. A UI scale for bad eyesight (egui
     scales the whole UI natively): Ctrl + / Ctrl -, remembered, no other setting ([Settings](#settings-in-the-cogs-overlay-or-where-theyre-used)).
     **As built**: a card follows its
     device's state: "offline" in orange during a short dropout (it may come back by itself), "gone" in red past
     the grace period (its notification orange for a device the profile marks optional, as go / no-go reads it). A missing device the profile uses gets the dashed gray outline and grayed text of an
     unused one, with its warning in red inside ("⚠ Gone for 9 s: is it plugged in?"); the red is
     what tells it from an unused card. The Games line shows the exe name and the builds found ("StarCitizen.exe
     (LIVE, PTU)"), never the raw pattern. The status bar carries the doctor line ("setup OK" / "ⓧ setup broken: needs a
     fix"). The bell is filled with the worst unread severity's color, with the count. One toast per story:
     "gone" replaces the same device's "offline" toast (the column keeps both as history).
     **The card's cog**:
     small and quiet at the bottom right of each card, in the corner, the stethoscope left of it, warnings on the
     left. A click on a used card still opens its stacks, so no hover for actions. Adding and removing are the card's
     ⊕ and ⊖; the cog holds the device's setup, **in this order**: Color…, Calibration…, Set up LEDs,
     Rename… (a twin's Tell them apart… after it), Remove this device… (H26), then "Ignore this device" last, the menu's
     only checkbox; later "Replaces…" (case B started by hand). **"Add all N devices to the profile"** above the cards
      when two or more aren't in it, never one set to "Ignore this device"; a device with parked stacks keeps its
     own "…" (its question).
     **Removing parks the device's stacks in an archive**: the profile stays clean, nothing is
     lost. One archive per profile, next to it, **not ending in `.toml`** (the profiles folder loads every
     `.toml`), e.g. `star-citizen.parked` (TOML inside): per removed device, its stacks from every mode (zones
     included) and the date. "Add to profile" on that device then asks "bring back its N parked stacks?".
     **"Add without them" is a fresh start**: what was made from the device goes, its own [axes moved by steps](#encoder-to-axis) too, and its
     parked stacks leave the archive, so they aren't offered again. Ctrl+Z puts it all back ([P25](EDGE_CASES.md)). What
     lives on another device's stack but reads the removed one (a condition, an LED action) stays in the profile:
     its input reads as off (C5) or the LED goes dark, and that card says so. If those inputs got new stacks meanwhile, bringing back
     asks per input: keep the new one, or take the parked one. The bring-back question is a yellow dialog.
     **As built**: the archive keeps the stacks as a profile writes them (modes and zones by ID,
     macros by name), with the modes, macros and LED sequences they use; bringing back splices them into the profile and
     reads it as one, so everything is checked in context. A zone read by a condition elsewhere: the user is told first, then chooses; removed anyway, those conditions are
     broken and read it again once it's back (P16); a mode or macro deleted meanwhile comes back (P17). A device "in" the profile is now one listed or with
     stacks of its own (`Profile::members`): a removed device only read from elsewhere no longer counts as used,
     nor blocks Switch on (watched: P18). Keeping a new stack over a parked one drops the stacks of the zones only the parked
     one defined. Parking a device again replaces its older entry; the archive keeps 10 numbered backups, as profiles do. Profile edits
     from home only while Off.
     **A new device replacing an old one**: its setup findings, then its card to add it ("The
     missing helpers' planning pass"); "it replaces…" is the rebind ([Device identity](#another-model-replacing-a-device-the-rebind)); inputs the new device lacks are flagged on its card,
     never dropped; `swap` (vJoy renumbering) is another matter.
     More space between the header's lines and the cards. Every card keeps room for its picture / icon (bottom
     right), even with nothing to show: all cards the same height.
     The controls line shows always, online or not (the binding's fingerprint has them). A problem and its fix go
     in the bottom band, left of the picture: the same height for every card.
     Top right of each card, level with its name, in a discreet gray (the size of the line under it, the
     text color at 50 % opacity: there if you look for it, never popping): the vJoy device(s) its outputs go to in this
     profile ("vJoy 1", "vJoy 1, 2"; nothing when unused), so devices sharing a vJoy show at a glance.
- **LEDs, open** (answered by "The LED canvas", above): a nice way to set LED control that doesn't
  confuse the user, when a stick has 2 or 3 LEDs and a throttle alone has 20: where each LED sits on
  the device, its live color, the baseline, what actions and modes do to it, sequences.
- **Who drives each output, and in what order, always visible** (higher priority). "The last
  live action drives an output" (C10) makes the order of actions decide who wins: in the GUI, every output shows
  the action driving it right now, the stack shows its order as a priority ("this one wins over those"), and
  an output driven by several actions says so. A hidden rule like this one makes "it's broken" reports that are
  really confusion.
- **No locks between the engine and the GUI**: the GUI reads live values from a snapshot the
  engine hands over without ever waiting (`arc-swap` or `triple_buffer`), and sends commands through a channel.
  A shared lock could make the engine wait for the GUI: input lag, which the GUI must never add.
- **Translation-ready**: everything a user sees is translatable: the GUI, the overlay, the
  user docs. The engine's messages (red flags, device online / offline, …) reach the GUI as **typed events**
  (a Rust enum with its values: device, mode, time), never as English sentences, and the GUI words them from its
  translation files. The CLI stays in English (a developer tool): its sentences can stay in the code.
  **The first language is US English**: color, center, gray, behavior, in the GUI and the user docs; in the code and the files' keys too
  (`color`, `group_colors`, `center-split`; no old spelling read).

### Settings: in the cog's overlay or where they're used

**The app-wide settings live in the cog's overlay** ("Our own title bar", the big overlay's
Settings tab: Startup, Your setup and Default times on the left, Add-ons and Drawing on the right; Hold inputs' combination in its App signals tab). **The rest
live where they're used** (the app decides most things where they happen; the language in the
footer, the zoom with Ctrl + / Ctrl -). `settings.toml` stores them all.
- **Language**: a dropdown in the footer showing the short name ("EN", "FR"), each language listed in its own words
  (more languages will come), **never flags** (a flag is a country, not a language).
  **French, the second language**: `crates/gui/i18n/fr.toml`, the same keys as `en.toml`, its
  words in [docs/wording/fr-glossary.md](wording/fr-glossary.md) (vous; a no-break space before `: ; ? !`; straight
  quotes; On / Off, hat, preset and deadzone stay English; "device" is « contrôleur »). The choice is offered on the
  opening words and in the footer, saved in `settings.toml`, and **applies at once**, no restart (egui redraws from
  the loaded words every frame). **A new install starts in Windows' language** (French Windows → French, any other
  → English) until the user picks. A key missing in French shows its English, never the raw key. French plurals:
  "one" covers 0 and 1. **Numbers follow the language**:
  French writes "0,3 ms" (a decimal comma) and "1 000" (a no-break space between thousands), English "0.3 ms"
  and "1,000"; one formatting helper per language, never a number glued into a sentence by hand. The number boxes the user types into (egui's own fields) keep "0.3"
  in every language. **The picker's look**:
  the style guide's "Dropdown" piece, the same as the profile picker's.
  **As built**: `[gui] language = "fr"` (a code we don't speak: Windows' language again);
  the footer's dropdown sits left of About ("EN", its list "English (US)", "Français"); the opening
  words' picker lists both. One language for the whole process (`i18n::set_language`): the window follows at its
  next frame, the tray's menu within a second, the device view's lines at the controller's next look. **Not
  re-worded**: notices already in the bell keep the words they came in; the engine's English sentences
  (`EditRefused`'s why, home's failure lines) stay English until they're typed.
  A colon after a label is written once in the files (`list.labeled`: "X : Y" in French), never joined in code.
- **Startup** (start with Windows, start in the tray, start Off instead of On): asked once in the doctor's first-run
  checklist, as **neutral lines** (a choice, never red). **Afterwards they live in the cog of our own title bar**,
  the big overlay's Settings, its first category: the three built ones, start On, start in the tray and **hide to the tray when
  switching on** (kept); "start with Windows" isn't built yet. No "to tray" button (the close's
  question offers it). "App signals…", "Back up everything" and "Restore…" are in the
  big overlay too, not in the doctor's footer (it only has the first-run lines).
- **Tutorials**: in the big overlay's Tutorials tab, "?" or F1 (the "column" above is this tab). "Show tutorials" next to "Reset all tutorials" in the Tutorials tab, or a note on the related
  tutorial cards; to try.
- **Updates** (sketch: [app-update.html](gui/app-update.html)): one check for SideStick and the add-ons, a category of its own in the
  big overlay's Settings: **"Check for updates"** and a box **"Check when SideStick starts"**, off by default (nothing sent unless asked, above): even a
  check shows the user's IP address to GitHub. **Nothing is installed by itself**: it's the user's decision to modify their system.
  - **SideStick's own**: when a check finds a newer version, the title bar gets a blue pill, "Update to x.y.z", beside the version. A click opens
    **what's new since the user's version**, every version they skipped included, to read before updating. Under it: a link to download it from
    GitHub by hand, "Skip this version" (the pill stays away until a newer one), "Later" and "Update".
  - **"Update"** saves the profiles and settings first (as "Back up everything"), downloads the zip, checks it, then closes SideStick and opens the new one. A toast
    says "SideStick is now x.y.z", with a "What's new" link. **It opens Off**, even with "switch on at start" ticked: a new version never takes the controls by
    itself. No "go back" button: the setup is backed up before and the older zips stay on GitHub, since a new version may write files an old one can't read.
    The opening words' "What's new" doesn't come up by itself after it: the user has just read it.
  - **"Get SideStick…"** (an add-on that needs a newer one) opens the same window. If nothing was checked yet, that click is the check. Nothing newer or no
    answer: our releases page.
  - **A failed check** is said beside its button, SideStick's and the add-ons' once when it's the same. A failed update is said in its window, or by a toast
    when SideStick had closed: the old version, open again, says why.
  - **How it replaces itself** (`crates/app/src/app_update.rs`): Windows never lets a running exe be overwritten. The zip, checked, is unpacked in a folder inside
    SideStick's own, "SideStick update" (same disk, and it proves SideStick can write there). **The new exe does the swap**, started from that folder. It's run
    once before SideStick closes, only to answer: if Windows or an antivirus won't let it run, it shows before anything has changed. Then it waits for
    SideStick, its helper and any other SideStick of that folder to end. A window still there after 3 s is woken, as a second launch does: 0.9.1's, minimized,
    never closes by itself. Each file is copied aside, then the new one put over it **in one move**, the exe
    last: at any moment, a power cut included, every file is there, old or new, and `SideStick.exe` opens. A file another program holds is waited for, 10 s at
    most. If a step fails, every file is put back, the old version opens and says why. Only the names in the zip are touched, a file of the user's stays.
    The exe keeps the name it has on this PC, so shortcuts and HidHide's tick (it goes by the path) hold. The old files go once the new version has opened.
    A note is left before the first file moves: after a power cut, the SideStick that opens finds it, opens Off and says the update was cut (or done, when
    the new exe was in place already). It can't be written (a full disk): nothing moves. A SideStick double-clicked meanwhile ends at once: the new one opens by itself.
  - **What one version starts another with never changes**: `update-ready`, `update-after --exe --pid --from` and the note it leaves (`update-result.toml`). An
    older SideStick runs a newer one's exe, and may read its note after a failure: they only grow.
  - **A development build never updates itself.** A tester build is offered the version it came before.
  - **While On**, the window opens and reads; Update is grayed: "Switch off to update." An update never cuts the controls in flight.
  - **When it can't**: a file that isn't what we published, no internet, a cancel: said in the window, nothing changed. A folder SideStick can't write
    in: said too, with the download by hand.
  - **The add-ons** keep their rows, their Update and their change logs in Settings › Add-ons (IDEAS.md "The add-ons list in Settings").
  - **Where it comes from**: two small signed files on our site say what's out, one for SideStick (`crates/core/src/app_update.rs`) and one for the add-ons
    (`addon_list.rs`), with the same keys. Two, since one wrong entry refuses the add-ons' whole list: a slip on an add-on must never keep SideStick from its
    update. Each zip comes from its own repo's releases on GitHub, SideStick's from SideStick's, an add-on's from the add-on's. GitHub answers with one
    redirect to its download servers: followed once, to `https` addresses of `githubusercontent.com` only. The signed fingerprint decides whether a file is ours.
  - **The check when SideStick starts** runs on a thread of its own once the window is up. One that fails says nothing (the log has it), one asked by a click says why.
- **Problem report**: a button in the header (it shows the report in full before anything is sent).
- **The rest, in context**: sounds on the notices' bell (all muted, or one kind off on a notice); UI scale with
  Ctrl + / Ctrl -; new actions' defaults with "Set as default" in the editor; "ask once per layer change", if it
  ever comes, on the question itself; press to find's modifier stays Ctrl. The axis handover time: [a default time](#default-times) of
  `settings.toml` only (150 ms). Overlay, voice cues and LEDs: in their own modules.
- **The header fills up** (the on-air button, updates, report, our own title bar's buttons): to watch.
- **Rule**: a new setting with no natural home is first a question: should it exist at all? If several pile up,
  what the cog holds is looked at again.
- A recipe "Where do I change…?" in RECIPES.md when they're built.

### Default times

No time is hard-set: each is a setting that every action reads, older ones too, per PC and not per profile.
- **One setting each, this PC's**: `settings.toml`, `[times]`, in milliseconds (`long_press_ms = 300`; every key with what it's for:
  [examples/settings.toml](examples/settings.toml)). An action left at its default follows it, in any profile, the ones already made too; a time the
  user set on an action stays its own.

  | Time | Default | Key |
  |---|---|---|
  | Button press: a pulse, a short press's click and the gap before the next queued one | 90 ms | `button_press_ms` |
  | Long press | 300 ms | `long_press_ms` |
  | Macro tap and the release after it, a cycle's row too | 90 ms | `macro_tap_ms` |
  | Macro wait | 200 ms | `macro_wait_ms` |
  | Macro repeat, from start to start | 500 ms | `macro_repeat_ms` |
  | LED wait | 1 s | `led_wait_ms` |
  | A cycle's hold back to row 1 | 600 ms | `cycle_reset_ms` |
  | A Loupedeck strip's part after a change | 1.5 s | `strip_ms` |
  | An axis's smoothing | 150 ms | `smoothing_ms` |
  | A slow and a fast blink, the LEDs' and the screens' | 1 s and 0.4 s | `slow_blink_ms`, `fast_blink_ms` |
  | The axis handover | 150 ms | `axis_handover_ms` |
  | A "Step" held down: before it repeats, then between two | 400 ms, 100 ms | `step_pause_ms`, `step_every_ms` |
  | A "Brightness" held down: between two levels | 200 ms | `brightness_every_ms` |
  | The start screen, once its checks are done (1.2 to 10 s: the last row's green has to be seen) | 2.1 s | `start_screen_ms` |

- **Its card in the cog's Settings**: "Default times", a line per time an action can be left at and one for the start screen, what it's for on hover. Faint at the app's own number; right-click: "Back to default",
  "All back to default" under them. Taken once the hand is off the box (Enter, a click elsewhere, a drag's end), then at once everywhere. The handover, a "Step" and a "Brightness" held down are the app's own feel:
  `settings.toml` only. A change writes only the times changed, so a line edited by hand with the app open stays.
- **Not among them**: a Loupedeck knob's click, played as a press of 30 ms and 20 ms up: it follows the hand, a longer one would lag behind it.
- **At the default and the same number are two things**: a time at the default shows **faint** in the editors, a typed one is
  the user's own, even at exactly the default's number; right-click: "Back to default" (as a macro's tap). A pulse's own
  length and a long press's have no box in the window: the profile file only (`pulse_ms`, `press_ms`).
- **In the profile's file** a time left out is at the default. A wait and a repeat are always written, so they say it: `{ wait_ms = "default" }`,
  `repeat_ms = "default"`, `wait = { ms = "default", … }`; a blink `blink = "slow"` or `"fast"` wherever an LED blinks. **Profiles, presets, app signals
  and parked stacks are format 2**. **A format 1 file is read once with the defaults of then**: any time at exactly its default's number (a wait of
  200 ms, a blink of 1 s, a strip's 1.5 s…) reads as at the default, its next save writes format 2. A recorded wait and a macro tap's own time stay. **A recorded
  macro's rhythm still stretches with "Macro tap"** (as built): the release after each tap is always
  the setting's, taken off the wait as it's recorded. Set longer afterwards, the pause after every tap of that macro gets longer by as much. An older SideStick refuses a format 2 file.
- **A shared profile plays with the other PC's times** wherever an action is at its default: that's what per PC means.
- **One fast blink**, the screens' and the LEDs' alike: 0.4 s.
- **As built**: `sidestick_core::times`: `TimeOf` (one per time, its key, its own default and its range) and `Times` (this PC's). An action holds no time
  at its default (`None`, `Period::Slow`, `Smoothing::Default`), so nothing goes stale. The evaluator gets the times (`Evaluator::set_times`) and fills them in as it prepares or plays; a change while On is a live edit: at once, toggles, modes
  and presses kept, **a macro already running ends with the times it started with**. One for the process (`sidestick_gui::default_times`, as the language), read at launch, again at each
  Switch on; the engine looks at one number per update to see a change. A number out of its range is kept within it, an unknown key is a mistake said.

### Live output display

What the app outputs, seen from inside the app: otherwise only `monitor --vjoy`, in a terminal, shows it.
- **Use cases**:
  1. **See what goes to the game, from inside the app**: a **window of its own**, floating, not a panel of the main
     window. Light: outputs only, **the axes the profile drives always shown**, **buttons only while pressed** (as `monitor --vjoy`).
  2. **Find what drives an output**: press inputs, watch which output lights, **Ctrl + press** jumps to that input in
     the editor: press to find **while On** ("App states"). It
     works **while either window has the focus**, the main one (home included) or the live output:
     on home a press lights its device's card, Ctrl + press opens the device view on that input; from
     the live output, the main window comes forward on it. Never while neither has the focus (in game).
  3. Not shown: what's still free (the user is in the editor when they need it).
  4. **Off really lets go**: switching off, every axis back to rest and every button released, seen there.
- **Only by a deliberate action, only with the GUI**: it opens when the user asks, in the GUI, off the
  game, to figure things out. It never opens by itself and never floats alone beside the game: the main
  window going to the tray takes it along.
- **In code**: a second egui viewport (a real Windows window of the same app), drawn only while open; the
  engine hands it the outputs only while it's open, so closed it costs nothing. **An immediate viewport**: drawn inside the main
  window's frame, so the two windows have one paint to wait for. A deferred one (its own paint) starved the main window
  whenever the live output got input: Windows handed the paints to the live output first.
  The cost, accepted: while it's open the two windows draw together, one frame for both (measured before the true
  60 fps, "The stack editor" point 8: our drawing ~2 ms a frame instead of 0.5, our GPU share 1.4 % instead of 0.6, no game; since the true
  60 fps, ~60 frames a second while something shown moves and next to none at rest). Last resort if it ever starves again: the live output as a
  second process (its own thread and paint queue), like the notifier.
- **The design** (sketch [live-output.html](gui/live-output.html)):
  1. **The on-air button**, right of the switch: a broadcast sign `((•))`, drawn by the app (crisp at every scale),
     hover "Live output". **Grayed and not clickable while Off**, **lit in the On green while On** (not red: red is a
     level), **pressed while its window is open**. A click opens or closes the window. Not in the footer (busy
     enough) and not in the tray menu (a deliberate action).
  2. **The window**: "SideStick" in the Windows title bar, and **its own header "Live output"** in our style, on the
     left of a strip under it, in line with the mix (the heading's size less 2 points,
     in the titles' gray). **Only the vJoy devices the profile drives** (the others never
     show), one card each, the cards well apart (room to spare, readability first).
  3. **On each card**: on top, a **segmented line in the colors of the real devices driving it in the active
     modes** (a merge shows its real devices, never the virtual one, as in the editor), their names on
     hover; changed only when a mode switches. Worked out by the engine at a mode switch, when the window
     opens, at a profile switch or a live edit, never per update: the stacks in charge, their enabled actions to vJoy
     (a macro's vJoy buttons too); a zone counts as the devices of the axes defining it; conditions don't count. Then
     **the axes the profile drives on it, in any mode** (room; a mode switch doesn't
     reshape the card), a bar with its name, a center tick and its value in %; on hover, only "Ctrl+click goes to the input driving it" (not vJoy's raw number). **A
     one-sided axis** (every axis action on it one-sided, or a part of an axis) **reads 0 … 100 %**, filled from the
     left, no tick (-100 … 100 confused). **Ctrl + click on an axis**, or on a button's or a
     hat's chip (it fits Hold inputs, held inputs keep their chips), opens the editor on the input
     driving it in the active modes (the last in charge, C10; a merge's first source, a zone's axis), in the mode its
     stack lives in, the main window brought forward, its input lit and scrolled to in
     the inputs list as Ctrl + press does. Then **buttons and hats only
     while pressed**, chips in number order ("3", "12", "Hat 1 ↗"), in a band of fixed height so the window doesn't
     jump.
     **A "Keyboard and mouse" card**, first, when the profile sends keys or mouse
     buttons (an action or a macro): the keys and combinations held and the mouse buttons, as chips. Held while the
     profile's game isn't in front, they aren't sent: a line under the chips says so, its room always kept so the
     card never changes height.
  4. **The live mix under the header**: **one line per mode layer in its mode's color, the base on top, each
     temporary mode below it** (the user reads up from the outputs, the layer that wins nearest; the same
     order as the editor's "current mode"); and the mix written on the right of the header in the modes' colors,
     "Combat + Missile" (color and text). Missile held over Combat, then the base
     switched to Flight: the top line turns Flight, Missile's stays. **The Default mode shows only alone**:
     with a mode over
     it, Default has no line and no word ("Combat + Missile", not "Default + Combat + Missile"); with nothing over
     it, "Default" and its line, so the mix is never empty. The editor keeps Default as it is. A profile without
     modes shows no mix.
  5. **While Off**: it stays open, showing what vJoy holds (axes at their rest, as ["Engine states: Off / On"](#engine-states-off--on) says it: a calibrated throttle at 0 % whatever its Range; no chips), grayed, "Live output · Off" in its
     header; its ✕ closes it (the on-air button can't, grayed).
  6. **As a window**: resizable, **always above the main window** (no pin), its place and size
     remembered across launches (`[gui] live_window` in `settings.toml`, saved as it closes or the app does; a place
     on a monitor that's gone: the default), closed with the app, to the tray with the main window.
     Opened the first time in a session, it grows to show every card, within the screen; a solid scroll bar, in the
     text colors, whenever something is still below the edge (an axis missed).
  No deadzone drawn on the output bar (a deadzone is the input's side; the axis editor shows
  it).
  7. **Its tutorials** (the window comes with them). Concepts, not where to click; not about editing, so no "works while On" line.
     - **"Live output"**, on the on-air button the first time it lights: "This shows what the game gets: a window
       with your vJoy devices, moving live. It lights while On: switched Off, nothing goes to the game." Where:
       "Switch on: it lights up next to the switch."
     - **"What the game gets"**, over the window the first time it opens: "One card per vJoy device your profile
       drives. The colored line on top: the devices sending to it right now. Under the title, your modes: the base
       on top, a mode held over it below, written out on the right. Buttons show only while pressed." Where: "Open
       the live output, with the switch on."
     **Built**: "onair" and "output" in a "Live output" group of the tutorials column; the second
     shows inside the live output window (its own viewport), centered over the cards under a light shade.

### Hold inputs: tuning by feel

- **Use case**: tuning a zone or a curve by feel, while On. Playing Star Citizen, the left stick's X has a
  zone on each side for "lean left / right"; the right edge is hard to find by numbers. The user holds the stick
  where it should trigger, holds that position, lets go of the stick and edits in the GUI with both hands
  until it triggers just right.
- **Where it holds**: **between the doctor and the stacks**: the stacks get the held values as if the hand
  were there, so zones, curves and conditions behave exactly as they would.
- **An editing tool, not a flying feature**: toggled by **Ctrl+Shift+A**, in game or in our window (below).
- **The rules** ((1) is the last point below): (2) **never forgotten**: an orange "Inputs held: Ctrl+Shift+A to let
  go" line in the header while held; released by itself on switching off, a profile switch and the window going to
  the tray. (3) **Letting go eases**: back to the real stick through the **axis handover's ease** (Conditions,
  "Axis handover", 150 ms, [a default time](#default-times)), never a jump. (4) **"Edge here"** in the zone panel, one click: **the whole
  zone moves, keeping its length, its nearest edge on the held position** (one behavior,
  predictable; a zone running to an end of the travel is then dragged back there by hand). Grayed while nothing is held. Finding the zone: press to find (Ctrl + the input).
  Sketch [hold-inputs.html](gui/hold-inputs.html). **No epsilon**: the edge lands on
  the held value, a zone's range being inclusive. In the code: core `hold.rs`, `travel::edge_here`.
- **One key combination, in game and in our window: Ctrl+Shift+A**.
  Ctrl+Shift like Ctrl + input for "find"; A because it falls under the
  fingers of one hand, the other one on the stick (Z is redo, ours and everyone's; H too far). Details:
  - **Global**, through Windows' `RegisterHotKey`: not a hook, the good citizen rule holds (what OBS and Discord use).
    **As built** (alone it works in WoW, not in Star Citizen): a game reading the keyboard raw
    turns Windows' hotkeys off while in front, so the press is read from the keys' state every 15 ms while On
    (read-only, still no hook); the registration stays, so no other app gets the combination.
    Not a stick button: not everyone has one to spare.
  - **By position**: the key where A sits on QWERTY (Q on AZERTY), translated to the current layout; the app shows
    the user's own letter.
  - **Registered only while On**, so it takes the combination from other apps (the game included) only then; a
    setting changes it. If another app has it already, said (orange), and the combination is free to change.
  - **A short sound** when inputs are held and when they're let go, since the orange line
    can't be seen from the game; **and on the LEDs**: the app signal "Inputs held" ("The LED canvas", point 17).
  - The same combination lets go; switching off, a profile switch and the tray still let go by themselves.
  - **As built**: `[gui] hold_key = "Ctrl+Shift+A"` in `settings.toml`, set from the big overlay's App signals tab, the
    Inputs held row (registered again at once while On) (Ctrl, Alt or Win needed; a letter or digit is
    its QWERTY place, F-keys and the like by name), read at each switch-on. **The combination is the physical key**,
    not where a letter sits on one layout: **shown everywhere with the letter printed on the
    user's own key** (Windows names the key in the current layout from its place), so on a French keyboard the key
    marked A shows A, never Q, in the row and in the line under it. The sound is our own two-note chirp, rising on hold, falling on let go (the same on
    every PC, not Windows' sound scheme); off with the notifications' `sound = false`. A combination another app has:
    an orange "isn't free" notice, no Hold inputs until it's changed.
    **At each switch-on**, a yellow notification (a toast) says the combination, **bottom right**, the only toast
    there (on the left it's in the way); "isn't free" too, as the one replaces the other in place.
- **(1) Every axis held, the buttons live**.
  A zone's button is worked out from the held axis, so moving its edge shows it trigger or let go at once.

## Releases and reporting

One setup can't settle everything: other devices, brands and PCs may behave differently. So the app itself must guide its
users, check things and collect what's needed to fix a problem.

- **Everything is named SideStick**: the exe (`SideStick.exe`), the zip, the settings folder (`%APPDATA%\SideStick`), the backups
  (`Documents\SideStick backups`), an exported profile (`.sidestick.toml`), a report's subject (`[SideStick report]`) and the code's own names (`sidestick-…`, `SIDESTICK_…`).
- **English first**: docs and guides in English; a report in any language is fine.
  Logs and report contents stay language-neutral (English keys, numbers, events).
- **`sidestick doctor`**: checks every prerequisite (vJoy installed and enabled, HidHide installed, exe
  whitelisted, devices visible) and says in plain words what's missing and how to fix it; never changes vJoy or
  HidHide itself; also at first run in the release app ("First-run help"). A guide with screenshots for the
  manual steps (HidHide whitelist, SmartScreen "More info → Run anyway").
- **The release zip**:
  1. **In it**: `SideStick.exe`, the guide (English and the French draft), `LICENSE` (the GPL ships with the exe)
     and **the change log, with the known bugs and the hunts going on** (a user knows what's already
     known). **Never an add-on**: each has a zip of its own, `sidestick-msfs-<its version>.zip`, in a GitHub release of its own, never in SideStick's. Unzipped anywhere, run; nothing installed; everything written goes in `%APPDATA%\SideStick`; to remove
     it, both folders (the guide says so). The translations are in the exe, vJoy's DLL comes from vJoy's install,
     the pretend switch is dev builds only (`debug_assertions`).
  2. **A version for everyone or a tester build** (`tools\release.ps1 -Public` or `-Tester <n>`): a version's zip is `SideStick-<version>.zip`, its section in the change log
     `## SideStick <version>`. The script refuses a version not built from the public repo, with a section still "not released yet" or with tester builds in its change log
     (`-Draft` only warns).
     **Built by a script in `tools/`**, not in CI: a release build with Microsoft's C++ runtime inside (a fresh PC may not have it, the script stops if the exe asks for it), the version, date
     and commit written into the exe (About, every report); a tester build's zip is `SideStick-<version>-t<n>.zip` (`t1`: tester build 1).
     `sidestick_core::build` reads `SIDESTICK_TESTER`, `SIDESTICK_BUILD_DATE` and
     `SIDESTICK_COMMIT` at compile time: "0.4.0-t1 (2026-11-30, 5a6d95a)" in About, reports, crash files, the session
     log and the LED share; "0.4.0 (dev build)" without them. The opening words compare "0.4.0-t1", so a new tester
     build of the same version shows What's new again. **The What's new tab shows `CHANGELOG.md`**, built into the exe
     (its headings, bullets, bold and code; English for now).
  3. **Delivered as a GitHub release** of the repo, tagged.
  4. **Unsigned** (the other Gremlins are unsigned too, gamers are used to it): the guide covers
     SmartScreen's "More info → Run anyway". Windows 11's **Smart App Control** blocks unsigned apps with no way past
     but turning it off: **the guide explains it**, honestly, the cost included. **Since Windows
     11's April 2026 update it can be turned back on** without a reset (Microsoft's FAQ); an older Windows still needs one. Signing is worth it only
     with a vJoy fork (IDEAS.md "Fixing vJoy's driver ourselves", paths 2 and 3: the same signing).

**Reporting**. Many reports are confusion before they're bugs, so every report meets the known answers first.
- **Zero friction** (a frustrated user who needs to think will just not report): one action to start,
  one sentence to write, one paste to send.
  1. One entry point: a "Report a problem" button (GUI) or `sidestick report` with no options; after a crash
     or a bad session, offered at the next start.
  2. Everything technical collected automatically: no technical question for the user.
  3. One optional question: "What happened? (any language)". Empty is fine.
  4. **Recipes only on a strong match**: RECIPES.md ships with the app; one line "This might be it → [open]", with
     "No, send it" as the default; a weak match shows nothing. Solved → nothing sent; not solved → the report
     carries the recipes that were shown.
  5. Sending: a new email already addressed to sidestick@ktall.org, subject starting `[SideStick report]`, the report's
     text on the clipboard (Ctrl+V, Send); GitHub users: a pre-filled issue page (templates: bug / feature /
     suggestion / other), the text to paste. **Text, not a zip**: a zip may be caught by mail filters.
  6. The channel is asked once, then remembered; email by default.
  7. **Email and issue forms**: the mail's subject
     `[SideStick report] <kind>: <short>` (kind: crash, LED share, problem). **Four
     GitHub issue forms** (`.github/ISSUE_TEMPLATE/`, YAML), each adding its label: **Bug report** (what happened, any
     language; the report's text; the version: `bug`), **LED share** (the device; the share's text: `led-share`),
     **Idea** (what, why: `enhancement`), **Something else** (free text). Blank issues off, a contact line "Prefer
     email? sidestick@ktall.org". The app's "Open a GitHub issue" picks the form by its link and pre-fills the version and
     the cause; the text is pasted by the user (a link never carries the report).
     **The forms, as built** (`.github/ISSUE_TEMPLATE/`): `1-bug.yml` (fields `what`,
     `about` (SideStick or an add-on, to tick), `report`, `version`, `cause`), `2-led-share.yml` (`device`, `share`, `notes`, `version`), `3-idea.yml` (`what`,
     `why`), `4-other.yml` (`what`); `config.yml` turns blank issues off and offers the email (its link the guide's report page: GitHub drops a `mailto:` link). The app's link:
     `https://github.com/sidestick-gremlin/sidestick/issues/new?template=1-bug.yml&version=<v>&cause=<kind>` (URL-encoded), the
     LED share's with `template=2-led-share.yml&version=<v>&device=<name>`. The field IDs are what the link fills:
     a rename breaks it.
- **"During normal use, the app sends nothing"**: a report the user chooses to send is not
  normal use, so one-click sending by the app is allowed if it makes reporting clearly easier. To weigh
  (one click needs a way to send without the user's mail credentials).
- **Who sent a report is never published**: a ticket made from an email carries the report's data, already anonymized by the app,
  not its sender.
- Later: tell the sender back (issue link, "fixed in 0.5");
  a "known issues" list in the app; tags on recipes for matching.

## Usability

- Live view of all inputs and outputs.
- **Press to find**: hold Ctrl while pressing a physical button or moving
  an axis, and the app jumps to and highlights its mapping. **Only while our window is focused** (no global
  keyboard hook, nothing fires in the background while in game). ~~Without the modifier, nothing happens: no
  always-on mode, no setting to toggle.~~ **Updated**: without the modifier, a press highlights
  its input (Off and On); only the jump needs the modifier (GUI, views and navigation, point 6).
  **In Off, as built**: the engine isn't running, so the
  controller reads the bound devices itself on a thread of its own (read-only DirectInput, non-exclusive: vJoy,
  HidHide and Joystick Gremlin untouched), only while the device view is in front and the window focused. A
  button pressed, a hat pushed or turned, an axis moved **15 % of its travel** (was 10 %: a bit too sensitive) from where it was last counted
  (noise never lights it) lights its row in the device's color, fading out over 1.5 s, and the device's row in
  the left column; Ctrl held jumps there (device and input; the mode stays). The modifier is Ctrl (no setting unless a
  tester asks: [Settings](#settings-in-the-cogs-overlay-or-where-theyre-used)). **While On** (App states, for the live output display): from
  the engine's own readings, only while the GUI asks, never a second reader of the devices.
- Conflict warnings (two mappings driving the same output).
- Undo / redo, automatic profile backups and history.
- Cheat sheet: a generated overview of the bindings, per device and per mode (what each button / axis does),
  to print or keep on a second screen. **Text-based for now.** Graphical version is for later:
  see [Device layouts](#device-layouts).

## Device layouts

**Later, not core** (see IDEAS.md). Design kept here so it's ready when we get to it.

A layout is a picture of a device with a box per physical control, used for the graphical cheat sheet and
as a live view (a box lights up when its control is used; pairs with press to find).

- Source images: manufacturer schematics (e.g. Virpil's, which have an empty box per control) or any picture.
- A layout file = image reference + list of boxes: rectangle on the image → input (button / axis / hat).
- **Physical location is what matters.** The app shows the input number the device reports *now*, not the
  number printed by the manufacturer (which may be out of date after reconfiguring in vendor software).
- Layout editor: load the image, draw a box, press or move the physical control to assign it.
  Possible helper: auto-detect the boxes on Virpil-style images, the user checks.
- The user picks the layout for each device once (stored with the device binding): the mounted grip can't be
  detected (Windows sees the base).
- Optional boxes (e.g. Virpil's dashed boxes for alternative modules) can be shown or hidden.
- Manufacturer images are **not committed to git** (copyright). Only layout files are; images live in a local
  folder on each machine.

## Vendor built-in mode switches (not supported)

Some devices shift in hardware: e.g. the Virpil VMAX throttle's 5-way shift modifier makes buttons A–F report
as different button numbers depending on a rotary position. Rule for now: **not supported**. Use plain button
presses (one per position) and our own modes instead. The app shows a warning popup explaining this
(e.g. when a device is known to have such a feature). Support may come later (see IDEAS.md).

## Reliability

- Fail safe: if anything crashes or a device disappears, outputs center and buttons release. **What it guarantees**:
  on a crash that stops the engine, vJoy back to rest, every key and mouse button up and
  the LEDs back to the device's own, **before** the crash file or any restart. As built: the engine's loop lets its
  outputs go first; the window's helper (the GUI's controller) switches the engine off as it crashes, is restarted
  once with a red flag, a second crash within 60 s leaves the app Off saying so; a crash on the window's own thread
  (the tray's wait) counts as a window crash, and the app never ends before the engine is Off. A window that won't
  open after the first one (a GPU driver reset) is no crash: tried again after 3 s, 6 s and 15 s (the engine runs
  on, the dot answers), and the app stops, as after too many crashes, when the 4th try fails. A window crashing within 5 s of its start (a GPU reset making wgpu
  panic) takes the same waits before the next one. The crash files of those
  threads (the engine's from the moment vJoy is taken, its setup and its end too) wait until the outputs are let
  go, 2 s at most: if letting go hangs, a watchdog writes the file anyway. Its limit,
  accepted: a process killed outright (End task, a power cut) runs none of it.
- Engine runs without the window (the tray, while On: GUI "Views and navigation" point 4), optional start with Windows.
- Input latency measured and shown.
- **Never go on half-working**: a helper thread that holds no state and touches no output
  (the device scanner, the foreground watcher; the LED thread too, whose state is sent again in full) is
  **restarted once** after a crash, with a red flag; while the
  watcher is down, nothing counts as in front (macros stop, keys go nowhere). A second crash of the same thread
  within 60 s, or any crash of the main loop, **stops `run`** (fail safe: vJoy to neutral, keys up). Every crash
  keeps its crash file. Test: `run --panic-thread scanner|watcher|leds`, `run --panic-after N`. `panic = "unwind"`
  stays: the fail safe runs while a panic unwinds.
  Test the GUI's helper: `SIDESTICK_PANIC_THREAD=controller` with `gui` (COMMANDS.md).

### Hot path

- **Events by default**: `run` waits for DirectInput's event notifications (wakes when a device sends data, at
  the latest every 20 ms for housekeeping); `--poll-ms N` polls instead; `run` falls back to 1 ms polling by
  itself if a device sends data without signaling it (D14).
- Measured then (debug build, a PC): the two sticks' sensors jitter all the time (~20-290 reports/s
  each, hands off), throttle and rudder are silent until moved, so events ≈ polling there (12.3 % vs 13.9 % of one
  core), but no 1 ms wait, and near zero CPU with quiet devices only.
- Device listing (~100 ms) runs on its own thread; open 2-6 ms, layout check 0.6 ms: longest gap ~2 ms while
  running (37 ms when a device comes back from a restart, cause not pinned down).
- **Device listing on Windows' word, with a safety net**: samply showed that listing every
  second was ~35 % of the app's CPU (~25 ms of CPU per listing; the profile logic is ~1 % of one core). Windows'
  device notifications (HID arrivals and removals, `sidestick_input::changes`) trigger a listing at once and another
  1 s later; a listing runs every 10 s anyway, since Windows' word alone isn't trusted (a device unhidden by
  HidHide, D5, sends nothing: found within 10 s). If Windows won't register us, every second as before. Reading
  devices is untouched, and a device that dropped out is still retried directly every second (D12, D15). On the
  PC: a replug and a VPC save each sent 4 notifications, none in between; both came back as before.

### The device map: one look at the start, then stick with it

Why (far too many calls to Windows): asking Windows "which devices are there?" (DirectInput's listing)
takes 0.5-10 s with a game running, and since the LED module (N) several places asked it: home every 5 s, press to
find, Find my LEDs, the LED thread after a replug. A device's addresses don't change while the app runs (the HID path
is built from the USB port, or from the serial number when there is one), and no user expects a device to turn into
another one mid-flight, nor HidHide's setup to change.
1. **At the start, the full look, taking its time**: the devices, the drivers, HidHide, the profile (the doctor's
   checks once built), and a **device map** from it: each bound device's reading address (DirectInput's instance) and
   its LED address (the HID path of its lights; Find my LEDs fills in the latest). In memory, made again at each
   start: nothing new in `bindings.toml`. A slow start is fine: a **waiter worth watching**, the gamer's "spooling up
   the engine" (replaces the question of the plain wheel vs
   home at once). Sketch: [gui/spool-up.html](gui/spool-up.html) (a
   turbine gauge winding up as the real steps land, never faked time; a step past 5 s says what's slow under the gauge;
   the doctor's checks plug in later).
2. **Then the map is used as it is**: home, press to find, Find my LEDs and the engine read it; none of them asks
   Windows. A device that drops and comes back is **dialled straight at its addresses**, reading and LEDs (a few ms,
   no listing; the LEDs get all their colors again at once, G4).
3. **The backdoor, off every path**: Windows' device notifications (the doorbell) and the 10 s safety listing stay, on
   their own thread, nobody waiting on them. They only (a) add a device that wasn't there at the start (plugged in
   late: it stays silent until it's ready) and (b) find a device whose address stopped answering (another USB
   port without a serial: one quiet listing there, the red flag only if that doesn't find it either). HidHide
   unhiding a device is found there too.
4. **A device that comes back different** (a VPC save that changed its buttons, D11, D12; a button that failed) is
   **not a new device**: it's reconnected from the map and the profile's live check (the findings, very light) tells
   the user what no longer fits, as a failure.
Replaces the 5 s home scan and the listings in press to find, Find my LEDs and the LED thread (lead 1 of 2026-11-14
moved them off the click path; this removes them). Performance: nothing on the hot path; fewer calls to Windows.
As built, step 1: the map's rules in `crates/core/src/device_map.rs` (unit-tested): a device listed and
found for sure joins (`Arrived`) or moves (`Moved`: another address, or D11's new controls at the same one); one not
listed keeps its entry (where to dial it); one to confirm is said once; a new PID with the same serial and vendor ID
is said (`UsbIdChanged`, the orange `DeviceUsbIdChanged` notice). A listing that changes nothing gives no new map (no
swap). Its use by the app (the start's look, the one backdoor): step 2.
As built, step 2 (`crates/app/src/device_map.rs`): **one backdoor thread** for the whole app makes the
start's look (DirectInput, then the LED interfaces), then lists only on the doorbell and every 10 s (the safety
listing asks the instance IDs first, the full listing only when they changed; the start and the doorbell list at
once: one DirectInput call, 5-10 s each with Star Citizen running); a changed bindings file is matched again without a listing. The
snapshot is an `Arc` swapped only by it; the window waits for the first one (15 s at most) before home, `run` alone
makes it at its start. Home, `run` (and its dial-back of a lost device), press to find and the LED thread read it;
`run`'s and home's scanners are gone. `ToLeds::Back` drops the stale handle and opens the map's path at once. The
LED thread lists the LED interfaces only for a device the map has no LEDs for (to say why). A device that drops
asks the backdoor for one quiet listing. Session log: `device map: the start's look found N of M bound devices in
X ms`, then a line per device plugged in, moved, with a new USB ID or to confirm.
**When the backdoor ends**: a crash restarts it once, by `run`'s rule while On
and the same rule while Off (the GUI's); a second crash within 60 s, or a plain stop (DirectInput refusing to start),
leaves it ended: every place keeps the map as it was, the reason beside it (home shows it). It's tried again at the
next Switch on or launch, not before (a known gap, small).

### Performance budget

In plain words: under ~2 ms a game can't notice us (a USB stick reports every 1-8 ms, a game reads its controls
once per frame, 7-16 ms at 60-144 fps).
- One update of a big profile, evaluation only ("thinking"): **< 0.5 ms**, worst case.
- Input → vJoy write: **< 2 ms**.
- CPU: **a few % of one core** with constantly jittering sticks (a real case).
- **Benchmark** (`crates/core/tests/benchmark.rs`, release, in CI): fails only on a blow-up, above a limit per profile (2× the budget for the real-sized one, 10× for the crazy user's), one test at a time (CI timings
  are noisy, ±30 %; hence the generous threshold), numbers printed in the CI log for the trend.
  Profiles: **real-sized**, from real Star Citizen JG-Ex profiles (4 devices, ~160 stacks,
  ~180 actions, 4 at most per input, 8 modes 2 levels deep, 4 conditions all reading vJoy button 127, the JG
  workaround M1); **crazy user** ≈ 10×: ~10 devices, ~1,600 stacks, ~40 modes, ~2,000 actions, hundreds of
  conditions and zones, a few repeating macros. Each measured with one input changing and with all of them.
- **Live numbers** (`stats.rs`): thinking time, update → vJoy, CPU %, in the session log's minute line always,
  on screen with `run --stats`.

### Offline devices, as built

- **Brief dropout** (offline less than 9 s, D15): what the device's inputs drive is frozen: outputs neutral
  (D4), but toggles, the presses actions hold (C1), zones, the temporary and toggle modes its buttons started all
  kept, and the conditions reading its inputs keep their last value (C5). A macro repeating
  while held stops, as on a release.
- **Back from a brief dropout** (D16, D17): an input that didn't change does nothing (no press, no mode switch,
  no click); one that changed follows (held = pressed, modes follow, M11) but fires no click or toggle.
- **Gone** (offline 9 s, D15): what its inputs drive resets (toggles off, held presses and its macros dropped),
  and the overlays its inputs started end, of either kind. The conditions reading its inputs read them at rest
  (released, outside the zone), then apply their own "not" (C5). A red flag in `run` (notifications later). Back after
  that, it starts like at launch (M11, X8).
- **Stuck base mode** (M12): when the gone device had a switch out of the current base mode (hard switch or
  "go to parent", on a stack in charge now) and no device still there (online or briefly away) has one, the mode
  stays put and a second red flag says so.
- A zone counts as part of its axis's device. Which devices are away carries over a profile switch.
- In the engine: `eval/offline.rs` (the evaluator sees a device as present when any of its inputs is).
- `run` says `back after N s` when a device returns and `first report after N ms` (`ready:` lines) once it sends
  real data, for testers' data on D10 and D15 (first-report wait 1 s, grace 9 s: set from the WarBRD, to adjust). A
  device that comes back while On drives nothing for 1 s, whatever it sends (D18: the ACE-Torq
  reports full rudder for half a second as it powers up).

## Profiles linked to executables

Each profile (set of mappings) can be linked to one or more executables.

- **Matching**: glob patterns on the full exe path, case-insensitive, `/` and `\` both accepted.
  `*` matches within one folder, `**` across folders. Regex may be added later if a case needs it.
  **A bare exe name** (no `/` or `\`, `sublime_text.exe`) matches that name in any folder, as `**/sublime_text.exe`
  ([P19](EDGE_CASES.md#profiles-and-executables)).
- **Several patterns per profile**, so one profile covers every build of a game, and launchers are left out.
- **Auto profile switching**: when a linked exe is running and in the foreground, its profile is active.
  Two linked games running: the one in the foreground wins.
- **"In game"** (for notifications): a linked exe is running **and** its window is in the foreground.
  Alt-tabbing out counts as not in game, so held notifications show.
- **Profiles with no linked exe** (generic profiles) never count as in game.

Reference example: Star Citizen. One install folder holds several builds
(`LIVE`, `PTU`, `EPTU`, `TECH-PREVIEW`, …), each with its own `Bin64\StarCitizen.exe`, and the game is
started from `RSI Launcher.exe`, which must not count as in game.

```toml
# profile.toml (format not final)
[profile]
name = "Star Citizen"
executables = ["**/StarCitizen/*/Bin64/StarCitizen.exe"]
```

This matches `C:\Program Files\Roberts Space Industries\StarCitizen\LIVE\Bin64\StarCitizen.exe`, the same
path under `PTU` or `TECH-PREVIEW`, and any install drive, but not `RSI Launcher.exe`.

**Default: one profile for all builds of a game.** Builds can sit on different drives (a real PC:
`C:\RSI\StarCitizen\LIVE` and `D:\RSI\StarCitizen\PTU`, launch traces in EDGE_CASES P13), which is the test
case for pattern generalization below: drive and build folder both differ. A per-build profile option is in
IDEAS.md.

### Linking a profile to an exe

Picking the right exe is tricky: launchers, stub exes that start the real process (e.g. Unreal Engine's
`Game.exe` → `Game-Win64-Shipping.exe`), overlays. So linking is done from what actually runs:

1. **Best guess**: while the game runs, the app suggests the most likely game process (a process with a
   visible foreground window, skipping known launchers and overlays). The user confirms or picks another.
2. **"Add a game"** (the Games dialog; it replaced the Detect button planned here): start the game, pick it from the
   processes running right now ("Watch the launch" or "Browse for the exe" when it can't be guessed).
   The full path is stored as a pattern (an exact path is just a pattern with no wildcards).
3. **Detecting again** (e.g. after starting another build of the same game):
   - the new path already matches a stored pattern: nothing to add, the app confirms the match
   - same exe name, different path: the app proposes a generalized pattern, replacing the differing folders
     with `*`, e.g. `…\StarCitizen\LIVE\Bin64\StarCitizen.exe` + `…\StarCitizen\PTU\Bin64\StarCitizen.exe`
     → `…\StarCitizen\*\Bin64\StarCitizen.exe`. The user accepts it, adds the path as a separate pattern,
     or cancels.
   - a different exe: added as an extra pattern for the profile (after confirmation)
- The UI shows the live match ("active: StarCitizen.exe, LIVE"), so a wrong link is visible at once.

**The Games dialog** (sketch [games-dialog.html](gui/games-dialog.html)): home's "Games" button
opens it, a floating card over home. **Off or On**: a link
touches no mapping, and switching picks it up at once.
1. **Linked**: one line per link: the game's name (Steam / Epic / GOG's library, else the exe), the pattern faint
   under it, where it matches on this PC ("LIVE, PTU"), a green dot while it runs. ✕ unlinks (Ctrl+Z).
   A pattern that matches nothing on this PC: orange, "not found on this PC: moved by an update? Start the game and
   link it again" (P12).
2. **Add a game**: the programs running with a window, ranked as `link` ranks them, the most likely first (the
   hints' sky blue outline, "most likely"); launchers, overlays and tools behind "Show all". A long window title (a
   browser tab's) is cut short, whole on hover. The list follows what
   runs (read again every second while the dialog is open). One click on **Link**.
3. **The same exe in another folder** (P8): a question under the list, the differing folder shown as "any folder":
   **Link every folder** (suggested) / Only this folder / Cancel.
4. **Its folder can't be read** (P11): linked by name, said in orange on its line.
5. **Watch the launch…** (P15, `link --watch`): for a game we can't guess. One button, on and off where it stands:
   "■ Stop watching (12 s)" in its place while it records; the program that stayed in
   front comes first.
6. **Browse for the exe…**: Windows' file picker; the path picked is
   linked as is (then 3 applies).
7. **A game already linked to another profile**: its line says so in orange ("Already linked to "Old SC": linking it here
   overrides that link"); Link moves it (the other profile loses that pattern; Ctrl+Z on each profile).
8. **The profile list shows each profile's link** (the app's colors): a dot by its name, **gray**
   no game, **green** linked, **orange** linked but never used: every build its patterns find on this PC is taken by
   another profile first (hand-written overlaps, a pattern made too wide). **A profile that doesn't load is there too**, last, its name orange
   ([P24](EDGE_CASES.md#profiles-and-executables)).

### Switching, as built

- **Profiles folder**: `run` with no file uses every profile in `%APPDATA%\SideStick\profiles\` (all
  preloaded) and starts with the last one used; `run <file>` still runs one profile, without switching.
- **Sticky**: a profile stays active until **another** linked game comes to the front. Alt-tabbing to a browser,
  Discord or the desktop changes nothing (P4: that only counts as "not in game", for notifications).
- **Timing**: a linked game must be in front **0.5 s** before its profile takes over (so a window flashing up
  for a moment switches nothing, P14), and the 2 s grace period (P9, P10) applies on the way out.
- **Linking from the CLI**: `sidestick link <profile>` lists the programs running with a window, most likely
  game first (launchers and overlays last), the user picks one; same exe in another folder: it offers the
  generalized pattern (P8). The GUI's Games dialog ("Add a game") does the same.
- **Backup**: `sidestick backup` zips the whole app folder (profiles, bindings) into a dated file;
  `sidestick restore <zip>` puts it back (the current files are backed up first), refused while the app runs ("close it
  first"), each file through the safe write. In the GUI: the big overlay's Settings, "Your setup" ("Files,
  storage and import / export", the global export); the CLI's `restore` merges and still takes an old profile zip.
- **A profile's export and delete** (the archive became "Export…" on 2026-12-03), from home's
  profile list: two buttons on each line, the name left (like the presets' list). **The whole line picks the
  profile**, no outline on the name; the two icons have no outline either, gray, **sky blue under the mouse**
  (`theme::list_row` and `list_icon`, the same for the presets' lists: curves, LED actions, macros, a preset taken in the stack faint). **📦 Export…** saves the profile's one text file ("Files, storage and
  import / export"); the profile stays. **✕ Delete** asks first: "Export a copy, then delete" (suggested; the file,
  then the profile, its parked stacks and their backups go) or "Delete" (the
  profile and its parked stacks go, its numbered backups stay next to it). Presets are never deleted with a
  profile (shared). A notification about a zip has a "Show in folder" link (Explorer, the zip selected). While
  Off only. **Restoring a profile zip** (`restore`, later the GUI's)
  puts back only the presets that are missing, never over one that exists (other profiles may use it, edited
  since); it says which it kept. A profile zip is told from a full backup by its zip comment.

### Linking games we know nothing about, as built

For an unknown game a launcher may start a stub that starts the real game and exits (P7), several processes
look like the game, and exe names can say nothing (P15). All read-only (good citizen rule). Re-evaluate after
using it (watch list).
- **`link --watch`**: run it before starting the game, launch as usual, say "I'm in" once playing. It records
  what starts, what comes to the front and who started whom (the `trace` machinery), and proposes the program
  that ended up in front and stayed there; stubs that exited and launchers are left out.
- **Ranking with no knowledge of the game**: a fullscreen or near-fullscreen window, known to a launcher's
  library, started by a known launcher, in front just before the terminal. Not done: per-process GPU use.
- **Game names from the launchers' libraries** (Steam, Epic, GOG: installed games and their folders): "Elite
  Dangerous" rather than `EliteDangerous64.exe`, later offered as the profile name.
- **Learning file**: `%APPDATA%\SideStick\known-programs.toml`, what this PC found out:
  the program picked in `link` is a game (with its name, ranked first next time); programs shown but not picked
  or always "already running" are helpers (they sink after a few marks); corrections by `sidestick known` /
  `known --forget` or by hand; the built-in list stays the seed. A file that doesn't read (a typo in a hand edit) is said and
  never written over that session: nothing learned until it's fixed. Later: testers' reports carry it (exe names
  only, picked games only), merged into the built-in list for everyone.

### The game-detect crate, as built

Game detection lives in its own crate, `crates/game-detect`, so other apps can reuse it (IDEAS.md "Keyboard
ecosystem"). GPL-3.0-only like the workspace.
- **Pure part** (tested on Linux too): `exe` (patterns), `switching` (0.5 s in / 2 s out), `known` (the learning
  file), `library` (`Game`, `game_of`), `events` (`GameEvents`: game entered / left from what's in front).
- **Inputs behind two traits**: `ForegroundSource` (what came to the front; `None` = nothing in front) and
  `GameLibrary` (installed games), with Windows implementations in `game_detect::windows` (the foreground
  watcher, the Steam / Epic / GOG readers, process helpers).
- **Output for other apps**: `windows::watch_games(patterns, callback)`, game entered / left on a thread of its
  own. A crashed watcher is restarted once; a second crash within 60 s ends it with `GameEvent::WatcherStopped`
  (the same rule as `run`). Several watchers may run in one process: each
  keeps its state on its own thread. SideStick itself uses the watcher and `switching` directly.
- Out of scope for now: a background helper shared by several apps, inter-process communication, plug-ins,
  macOS.
