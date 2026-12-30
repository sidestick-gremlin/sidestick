# To share with the community

Things we found while building SideStick that other people (sim pilots, tool makers, Virpil owners) could use.
Our small part in improving the world: post each one
where it helps (forums, Discord, the projects we learned from), then tick it here with where it went.

Add a line whenever we find something nobody seems to have written down. Plain facts, what we tested it on,
and a link to the details in our docs.

## Loupedeck Live

- [ ] **No answer to the handshake? Send a close frame first.** A session that ended without a WebSocket close
      frame (an app killed, Logitech's software quit) leaves the Live connected, and it ignores the next upgrade
      request. Send `88 80 00 00 00 00`, then the handshake again: it answers `101` at once. Also: Logitech's
      LogiPluginService holds the COM port, so quit it first. (IDEAS.md "The Loupedeck as an input device", "Seen on
      a real device".)
- [ ] **The "touch id" isn't an id**: the last byte of a touch message (`0x4D`, `0x6D`) changes while one finger rests on the screen (38, 46, 47, 50, 51, 52) and
      two fingers may have the same. A program that keys its touches by it leaves some down for good. A lift carries the finger's last place exactly: follow fingers by
      place. (EDGE_CASES.md D40.)
- [ ] **Its vibrations look like TI's DRV2605 effects**: `0x1B` takes one byte that matches that chip's numbered list (70 ramp down, 82 ramp up, 118 the 10 s buzz, 119 to
      123 the hums), far more than the 28 names the libraries have. On the Live, sending a faint one right after doesn't cut the first short (by feel). 123 is the gentlest.
- [ ] **The close frame tidies the device**: on it the Live clears its screen and sets its buttons back to blue.
- [ ] **The brightness command (`0x09`, 0 to 10) is the screen's only**: the round buttons keep their color as sent, so a program dims them itself. The
      device keeps the level after a close frame and is back to full after an unplug: send full before letting go (2026-12-25).
- [ ] **Its screen shifts colors**: a pure red looks orange, `FF8000` yellow, `8000FF` a plain blue, `FF00FF` violet and white is cold (by eye on a Live). Sent instead:
      `D00000`, `FF5000`, `B000FF`, `FF0090` and `FFE0D0`. Yellow, green and blue look right. The round buttons are real LEDs: their red is red.
- [ ] **A knob sends one message per click, never a bigger delta**, even spun fast (about 20 ms apart).

## Virpil LEDs

Context: everyone drives Virpil LEDs through Virpil's own `VPC_LED_Control.exe`, one LED per call, and nobody
seems to have looked further. The community protocol (charliefoxtwo's
[Virpil Communicator](https://github.com/charliefoxtwo/Virpil-Communicator)) documents one LED per report.

- [ ] **One report sets a whole board.** Virpil's LED report (feature report ID 2) has a color byte per LED
      place; fill several places and every one of those LEDs changes in a single write. A place left at zero
      leaves its LED as it is. So a mode change lighting 20 LEDs costs one write (~3 ms), not 20 (~60 ms).
      Tested on a VPC VMAX Prime throttle, firmware 2026. (DESIGN.md "LED control", "Seen on the PC".)
- [ ] **A write takes ~3 ms (up to 5) and blocks**: never send LED reports from the thread that reads the
      sticks, or the input lags. Send only the latest state per LED from a thread of its own.
- [ ] **Firmware 2026 report sizes**: the vendor interface (usage page `FF00`, `MI_01`) has feature reports
      2 (37 bytes, LEDs), 3 (209), 4 (20) and 255 (131), the same on a throttle, a rudder and two sticks. The
      community docs say 38 bytes for the LED report; Windows wants a buffer as long as the longest report
      (209), the LED report at its start. Check the report ID and size before writing: the same interface
      carries the device's configuration.
- [ ] **HidHide hides the vendor interface too**: an LED tool needs to be on HidHide's whitelist, like a
      remapper reading the sticks.
- [ ] **The default report** (`02 64 00 … F0`) puts every LED back to the colors of the device's own profile:
      the clean way to hand the LEDs back on exit.
- [ ] **Devices don't blink in step, whatever the host does.** Blinking LEDs on three devices (a VMAX Prime
      throttle, a WarBRD and an MT-50CM3 stick, firmware 2026), the host wrote all three within 2 to 7 ms of each
      other at every half-second, steady over 26 changes (our LED trace, 2026-11-17); yet the LEDs visibly land at
      slightly different moments, by a different amount from blink to blink. Each device (each board: the sticks'
      grip LEDs are a "slave" board the base passes the colors on to) applies a report with its own irregular
      delay. Don't chase perfect sync across devices from the host: it's in the firmware.

## Other findings

- [ ] **Telling identical USB controllers apart without a serial, LEDs included**: a device's HID interfaces (its
      input, its vendor/LED one) meet at one node in Windows' device tree, the first parent of the HID collection
      (`CM_Get_Parent`) that's neither `HID\…` nor a composite interface (`…&MI_xx`). Its instance ID is the serial
      when the device reports one (Virpil's sticks do: `USB\VID_3344&PID_40D7\01234500`) and the port when it doesn't
      (a DualSense: `USB\VID_054C&PID_0CE6\8&4A5B6C7D&0&8`), so twins differ there even through a hub (a Realtek
      hub, four Virpils, nothing flattened). Feeders that pair a LED interface to its stick by USB IDs alone light the
      wrong twin. (Found 2026-11-28; `usb_parent` in `crates/output/src/hid.rs`, `usb_tree_probe` to look.)

- [ ] **An egui/wgpu app on Windows never hears a logoff by default** (egui-wgpu 0.37, wgpu 30): egui-wgpu's
      default backends include OpenGL, and wgpu's OpenGL backend keeps a hidden window on a thread that never reads
      its messages. Windows takes the whole app for hung, waits 5 s ("is delaying system shutdown", winsrvext 100)
      and ends it without asking. Fix: Vulkan or DX12 only. Two more traps on the way: a thread that owns a window
      (winit's, once its loop returned) must wait in a message wait, not a plain sleep, or it counts as hung even
      with nothing queued; and `eprintln!` panics on a console already gone at a logoff. Check with
      `IsHungAppWindow` on each of the app's windows. (EDGE_CASES E5, found 2026-11-23.)

- [ ] **Any program can read HidHide's settings, no admin needed** (HidHide 1.5.230): open `\\.\HidHide` for
      reading, then its "get" requests (active, whitelist, blacklist). Mind the buffer sizes: exactly 1 byte for
      "active", and for the lists ask the size first (no buffer), then read with exactly that size; anything else
      is refused as "invalid parameter", which looks like an access problem but isn't. (DESIGN.md "The doctor".)
      **One reader at a time**: while HidHide's own window is open, opening `\\.\HidHide` fails with "access
      denied" (0x80070005); read again once the window is closed. (Found 2026-11-19.)

- [ ] **A VPC save makes the device drop out for ~5.3 s** (WarBRD): a remapper should wait longer than that
      before calling a device gone (we use 9 s). (EDGE_CASES D15.)
- [ ] **The VPC ACE-Torq rudder reports full deflection for ~0.5 s after it powers up** (2026-11-17, a replug, pedals
      untouched, read every millisecond): zeros first (DirectInput before the first report), then +100 % from ~37 ms to
      ~565 ms, then back to center in ~12 ms. A remapper that trusts a returning device's first report sends full rudder
      to the game for that moment: wait about 1 s after a device comes back before using it (EDGE_CASES D18).
- [ ] **Don't list DirectInput devices every second**: each listing costs ~25 ms of CPU; listen to Windows'
      device notifications instead, with a slow safety listing (we use 10 s). (DESIGN.md "Hot path".)
- [ ] **eframe 0.37 (egui) in the tray, on Windows**: a hidden window runs no `ui` pass, only `App::logic` (once
      a `request_repaint` asks): keep a tray icon current from there. A hidden window ignores a close (from the
      viewport command or WM_CLOSE): show it first. And a tray-icon / muda event handler is never dropped, not even by
      `set_event_handler(None)` (a set-once static: the call does nothing): one holding an `mpsc::Sender` keeps the
      receiving side waiting after the window closes (the app never ends). Hand it a slot you empty instead
      (seen here: tray Quit left the engine On).
      (DESIGN.md GUI "Views and navigation" point 4; `crates/gui/src/tray.rs`.)
- [ ] **Star Citizen, every build with one pattern**: `**/StarCitizen/*/Bin64/StarCitizen.exe` matches LIVE,
      PTU and the others, on any drive. (DESIGN.md "Profiles linked to executables".)
- [ ] **vJoy's command-line tool (`vJoyConfig.exe`, 2.1.9)**: without admin rights a change fails **silently**, exit
      code 0 and no message; with them it prints nothing either. Check the result with `vJoyConfig -t`, never the exit
      code. `-t -c 1 2 3` prints each device as the command that makes it again (a ready backup). Each change restarts
      the driver (~5 s); `-l` defers a change so several share one restart. (DESIGN.md "vJoy control" point 6.)
- [ ] **vJoy 2.2.2.0 (the BrunnerInnovation fork) over 2.1.9**: the upgrade resets the vJoy setup to vJoy's default
      (save `vJoyConfig -t -c 1 2 … 16` first). A device's old registry key can outlive it: the tool then refuses to
      create that number ("Device already exists. Use '-f'") although `-t` says MISSING. Each change restarts the
      driver and **every** vJoy device drops for a moment. 2.2.2.0 reports 16 axes (8 new: Wheel, Accelerator, Brake,
      Clutch, Steering, Aileron, Rudder, Throttle). (DESIGN.md "vJoy control" point 6.)
- [ ] **vJoy 2.2.2.0: a device stored under the old value name vanishes at the next driver restart.** On a
      PC after the upgrade, vJoy 1's registry key (`HKLM\SYSTEM\CurrentControlSet\services\vjoy\Parameters\Device01`)
      held its HID descriptor as `HidReportDesctiptor` (sic, the old misspelled name), devices made by 2.2.2.0's
      `vJoyConfig` as `HidReportDescriptor`. vJoy 1 worked until a `vJoyConfig` change restarted the driver, then
      showed MISSING with its key still there; writing it again with `vJoyConfig 1 -f …` (its own `-t -c` line) brought
      it back. Also: `vJoyInterface.dll` can't be loaded twice in one process (a second load pops "Creation of dummy
      window failed!" / "Call to RegisterClassEx failed!"): load it once and keep it. (DESIGN.md "vJoy control".)
- [ ] **DirectInput's device listing can take seconds while a game polls the same devices**: on a PC
  (4 Virpil devices, Star Citizen running, AMD card), `IDirectInput8::EnumDevices` took 0.5 to 10 s, varying by the
  minute (0.2 s at other times with the same game up), while `Get-PnpDevice -Class HIDClass` stayed around 400 ms. A
  tool that lists the devices on its UI thread, or at each focus change, feels "sticky" behind a game in waves, and
  it looks like GPU starvation (the game at 95 %) but isn't. Never list on a click's path: list on a thread of your
  own, on a device-change notice (`CM_Register_Notification`), and keep the devices open. (Found
  2026-11-14.)
- [ ] **vjoy.sys can blue-screen Windows when a program merely walks the device paths.** On a PC (vJoy
  2.2.2.0, driver built 2023-12-14), Git Bash's `find / -iname …` searching the whole disk reached vJoy's device and
  the driver read a null pointer (bugcheck 0x3B, `SYSTEM_SERVICE_EXCEPTION`, at `vjoy+0x6093`, process `find.exe`):
  Windows rebooted and files being written at that moment were left full of zeros. Any tool that opens or queries
  every device it finds can trigger it; a vJoy feeder never does. (Found 2026-11-16 with WinDbg on the minidump.)
- [ ] **A vJoy feeder killed outright leaves its device holding the last values, for whoever already reads it.** On
  a PC (vJoy 2.2.2.0): a feeder killed with End task (no cleanup) at an axis near its end and a button
  pressed; a program that was already reading the device (as a running game does) still saw that axis and that button
  held minutes later. A program that opens the device afterwards sees it centered and released, which can make the
  problem look gone when you check it from a fresh tool. So a feeder must put its devices back to neutral itself
  before it ends (on a crash too): nothing does it for it. (Found 2026-11-16, read through winmm `joyGetPosEx`.)
- [ ] **A vJoy driver restart silently disconnects every feeder.** On a PC (vJoy 2.2.2.0): the vJoy device
  disabled and enabled in Device Manager while a feeder writes: `vJoyInterface.dll` drops its handles, every later
  `SetAxis` / `SetBtn` returns FALSE and nothing takes the device again, so a game reading it sees it frozen where it
  was. A feeder that checks what each write returns can recover: `RelinquishVJD`, then `GetVJDStatus` (Free once the
  driver is back) and `AcquireVJD`, then write every value again (unchanged ones too). Back ~0.6 s after the driver.
  (Found 2026-11-16, read through winmm `joyGetPosEx`.)
- [ ] **Unplugging any serial port or drive makes `vJoyInterface.dll` let go of every vJoy device.** The DLL keeps a hidden top-level
  window (class `win32app_vJoyInterface_DLL`) to hear when vJoy's devices leave. Its `DeviceChange` calls `RelinquishVJD` on all 16
  for any `DBT_DEVICEREMOVECOMPLETE` (`DBT_DEVICEQUERYREMOVE` and `DBT_DEVICEREMOVEPENDING` too), without reading which device it's about, and Windows sends that one to **every** top-level
  window for ports and volumes. So a USB serial device (a Loupedeck, an Arduino) or a USB key pulled out mid-flight cuts every
  axis and button of any program feeding vJoy, until it takes its devices again. A HID stick unplugged doesn't. A feeder can
  protect itself: put its own window procedure in front of that window and drop a `WM_DEVICECHANGE` whose `dbch_devicetype` is
  neither `DBT_DEVTYP_DEVICEINTERFACE` nor `DBT_DEVTYP_HANDLE`. Worth a report to the maintained fork. (Found 2026-12-25 with a
  Loupedeck, vJoy 2.2.2.0, then read in the fork's source.)
- [ ] **A deadzone set in VPC software leaves no gap in the values: it holds the exact center, then rescales.** On a
  VPC MT-50CM3 (read through DirectInput, range ±32767): inside the deadzone every axis reads exactly 0 (tens
  of thousands of readings in a one-minute capture, no jitter at all), and past it the values start again from the
  center, smoothly. So a tool looking for a jump near the center finds none; a plateau at exactly 0 on an axis that
  otherwise jitters is the sign. Its width can't be measured from the values. (Found 2026-11-20, from a capture of the
  device setup.) **Not to be mistaken for a coarse stick**: a DualSense (256 steps per axis) has a step that reads
  exactly 0 too, and rests on it; but while the stick moves, 0 comes up about as often as its neighboring steps (0.6
  to 1.5 times), where a VPC deadzone's 0 comes up 8 to 60 times as often as any other value near the center; and
  held still, a coarse stick has few values near the center at all (26 on the DualSense, 161 to 2 600 on VPC sticks).
- [ ] **Virpil firmware `VPC-JOY-20261027`, what changed** (four devices, before and after, raw HID reports
  recorded, 2026-11-27): every device's input report ID went from **1 to 11** (the HID
  descriptors rewritten; DirectInput readers don't notice); **the VPC profiles are reset to new defaults, and the old
  exports don't load** ("not compatible"); the **logical buttons** a profile made are gone (the left MT-50CM3 35 → 32,
  the VMAX Prime throttle 55 → 51); the new defaults put a **Dynamical Deadband of 0.50 on every mini-stick** (as VPC's defaults did before: not a change of this firmware); the
  axes' steps in the output **doubled** (the WarBRD's X in steps of ~17 of 0 .. 60,000, ~8.5 before: the firmware, or
  fewer sensor counts in the new calibrations? Open). **After the flash, a burst of one-report glitches** on the
  WarBRD's mini-stick (Ry exactly 0 or 60,000 for 2 ms, back at center the next report, 15 in 40 s hands off, while
  it rested on its exact center count; VPC's "Link errors" at 0), after two clean minutes; **after a VPC
  recalibration, none in the next 12 minutes**. The cause isn't established (a burst could end by itself); the other
  mini-sticks showed none.
- [ ] **Virpils report on change, not at a fixed rate.** Raw HID reports, hands off: a stick or the rudder sends 260 to
  410 reports a second, each a flicker of the sensors' noise (none the same as the one before); the VMAX Prime
  throttle, all still, only a heartbeat every ~510 ms. So a "report rate" measured on a Virpil is how often its values
  change: steadier sensors, or a VPC deadzone, read as a lower rate. A VPC save pauses that device's reports ~0.9 s (a
  "SAVE VPC DEVICE" can drop it). (2026-11-27.)
- [ ] **A Virpil LED tied to a button in VPC repaints the device's LEDs over a remapper's** at that button's press (a
  VMAX Prime throttle, an LED left tied to a button in VPC's LED tab, 2026-11-27): a remapper's colors look lost
  at a mode switch while it wrote only the mode's LEDs. Clear those codes in VPC's LED tab.
- [ ] **LED writes don't disturb a Virpil's axes.** The WarBRD recorded hands off, 70 s, its LED blinking for 40 of them
  (80 writes, 2.3 ms each): no jump in its axes, the reports' rhythm the same with and without. (2026-11-27.)
- [ ] **Virpil sticks feel better calibrated by the remapper, with the VPC app's own deadzones and smoothing off.** An
  MT-50CM3 and a WarBRD calibrated in SideStick (ends, a rest band per side, VPC's deadzones and smoothing at zero)
  felt better than they ever had in years on Joystick Gremlin and VPC's tools. One person's feel for now:
  worth a short guide and a few testers' words before we share it. (2026-11-21.)
- [ ] **A DualSense's five player LEDs are three, mirrored by its firmware.** Bit 0 or bit 4 of the player LED byte lights
  LEDs 1 and 5 together, bit 1 or bit 3 LEDs 2 and 4, bit 2 the middle one: no single outer LED, no lopsided pattern
  (one pad, USB, 2026-11-22). Linux's player patterns are all symmetric, so it never shows.
- [ ] **Battle.net or the RSI Launcher repaints a USB DualSense's lightbar blue every few seconds** while running: a
  color written by another program shows for a moment only (seen 2026-11-22; which of the two not yet pinned down).
- [ ] **On Windows, a USB DualSense takes its output report only through `WriteFile`, 48 bytes.** Its gamepad interface
  (usage 01:05) says 48 bytes of output report (ID 0x02 and the 47-byte common part of Linux's `hid-playstation`
  layout, not the driver's 63); `HidD_SetOutputReport` (the control pipe) is refused with "A device attached to the
  system is not functioning", while a `WriteFile` of the same 48 bytes sets the lightbar and the player LEDs at once.
  (Found 2026-11-20, `crates/output/examples/dualsense_probe.rs`.)
- [ ] **vJoy 2.2.2.0: `GetVJDAxisExist` can say an axis exists when the device doesn't have it.** On a PC, vJoy
  1 set to 4 axes (X, Y, Z, Rx) in vJoyConf: Windows' game controller panel (joy.cpl) and the device's HID report
  descriptor in the registry (`HKLM\SYSTEM\CurrentControlSet\Services\vjoy\Parameters\Device01`,
  `HidReportDescriptor`) both have 4 axes, while `vJoyInterface.dll`'s `GetVJDAxisExist` says yes for all 8, from a
  fresh process too (buttons and hats agree). A feeder that trusts it maps axes the game never sees. Read the axis
  usages (0x30 to 0x37) from that descriptor instead. (Found 2026-11-20; `descriptor_axis_usages` in
  `crates/output/src/lib.rs`.)

- [ ] **The Turtle Beach VelocityOne Flight's trim wheel isn't endless**, though its optical encoder turns freely: the
  device counts the turns itself and reports the Dial axis from 0 to 1023, stopping at both ends (about 11 s of steady
  rolling end to end). It **comes back at 512 after a power-up or a replug**, whatever it read before, so the trim jumps
  to the middle in the game; and **each thumb stroke rolls back 2 to 5 counts** as the thumb lifts. (A tester's
  probe, 2026-12-10; EDGE_CASES.md H24.)

## MSFS

- [ ] **SimConnect's `ENGINE TYPE` calls an electric aircraft a piston**: the Volocity (18 electric rotors) reads 0
  (piston) with `NUMBER OF ENGINES` 1 in MSFS 2020, as the C172 does; a piston helicopter (the Cabri G2) reads piston
  too, `helicopter` (3) being the turbine kind only. A tool sorting aircraft by engine type can't find the electric
  ones that way. (IDEAS.md "The MSFS add-on, its first step", point 2.)
- [ ] **SimConnect's `CATEGORY` (a text) does tell helicopters apart**, piston ones included: the Cabri G2 reads
  `Helicopter`, the C152 `Airplane`; the Volocity (an electric multicopter) reads `Airplane` though, and carries a token
  1 gallon of fuel (`FUEL TOTAL CAPACITY`), not 0. Ask for it as `SIMCONNECT_DATATYPE_STRING256` with no unit, in a
  data definition of its own.
- [ ] **SimConnect never says an `L:` name is wrong** (2026-12-18, MSFS 2020 in a flight; in the main menu no answer
  at all, not even an error): a made-up `L:` name reads 0, no exception, while a misspelled variable or unit gets
  exception 7 (name unrecognized) on `AddToDataDefinition`, then 3 on the request. Case is ignored in a variable, a
  unit and an `L:` name (`L:xmlvar_yokehidden1` reads the yoke's 1), but not spaces (a double space is refused) and
  not the prefix (`l:` is refused).

## Unknown LED devices (a tester's shares)

- [ ] **A device's LED outputs can sit inside its game controller's own collection**, not in a vendor collection of
  their own: the Turtle Beach VelocityOne Flight (output report 3 on page `FF00` inside its joystick collection) and
  the Winwing PAP-3 (reports 2 and 240). A tool that looks for vendor collections misses both: look at the output
  and feature fields' usage pages instead. **Winwing writes its vendor page as `00FF`**, a page the HID spec leaves reserved
  (its vendor pages are `FF00` and up). (EDGE_CASES.md G24; `share::led_support` in `crates/output`.)
- [ ] **Windows' description of a HID interface can be read back from a file**: the preparsed data
  `IOCTL_HID_GET_COLLECTION_DESCRIPTOR` gives, saved as bytes and copied into an 8-byte aligned buffer, works with
  `HidP_GetCaps` / `HidP_GetValueCaps` / `HidP_GetButtonCaps` as the live handle's does. A remote user's device can
  be decoded on another PC with Windows' own parser, no descriptor reconstruction needed (tested on the two shares
  above; `hid.rs` tests in `crates/output`).
- [ ] **MSFS 2020's `BRAKES` event is a pulse, its repeat rate the braking force**: one send gives about 3 % of left
  brake and falls back to 0 in about 0.3 s; one every 100 ms builds to about 66 %. A tool sending "brakes while held"
  brakes as hard as it repeats; `AXIS_LEFT_BRAKE_SET` / `AXIS_RIGHT_BRAKE_SET` give full braking at once. SimConnect's
  axis events (`AXIS_ELEVATOR_SET`) skip the sim's sensitivity curve (read back on a straight line) and queue nothing
  at 1,000 sends a second. An unknown event name is refused at `MapClientEventToSimEvent` (exception 7, name
  unrecognized), so a tool can check its names at connect; each send of it after raises exception 1. Measured with SideStick's send probe (`msfs-telemetry --send-check`), 2026-12-20, MSFS 2020.
- [ ] **In MSFS 2020 a device binding wins over SimConnect's axis events**: with one stick axis bound in the sim (through vJoy) and also
  sent as `AXIS_AILERONS_SET`, the two don't fight; the binding's value is the one the aircraft takes. A tool sending axes
  must ask the user to unbind that axis in the sim. Seen 2026-12-20 with SideStick, each curve inverted in turn.
- [ ] **MSFS 2020's `AXIS_THROTTLE_SET` takes -16383 to 16383**, not the 0 to 16383 its SDK page says: -16383 reads 0 %
  (idle), 0 reads 50 %, 16383 reads 100 %, on a straight line. Its axis events' directions aren't documented: at
  -16383 `AXIS_ELEVATOR_SET`, `AXIS_AILERONS_SET` and `AXIS_RUDDER_SET` all read +1 in their position variables. By feel,
  with sticks mapped straight, the ailerons need reversing and the elevator doesn't. Measured with SideStick's send probe
  (`msfs-telemetry --send-check`, its part 6 and `--axes-only`), 2026-12-20, MSFS 2020, a C172 on the ground.
- [ ] **In MSFS 2020 the throttle has two families of events, and only one moves the aircraft's own levers**: for a bound axis the sim itself sends
  `THROTTLE_AXIS_SET_EX1` (`THROTTLE1_AXIS_SET_EX1` to `4` per engine), -16384 to 16384. On the A320neo it moves the cockpit's levers, where
  `AXIS_THROTTLE_SET` and `AXIS_THROTTLE1_SET` spool the engines with the levers left at idle. On a C172 both read the same. A tool driving a throttle should send the
  `…_AXIS_SET_EX1` ones. Heard and sent with SideStick's probe (`msfs-telemetry --watch-lever`, `--gentle`), 2026-12-22.
- [ ] **On MSFS 2020's TBM 930 nothing sent through SimConnect moves the drawn power lever**: `AXIS_THROTTLE_SET`, `THROTTLE_AXIS_SET_EX1`, `THROTTLE_SET`, their engine 1 ones and
  `GENERAL ENG THROTTLE LEVER POSITION` set directly all change the power and that reading (up to 30 %), the lever staying still. It follows the mouse (the sim says `THROTTLE1_SET`, -2458 to 16384: reverse
  is below 0) and an axis bound in the sim (`THROTTLE_AXIS_SET_EX1` then `THROTTLE1_SET`, at each change). **Why**: the cockpit catches the sim's own key events before the engine does (its input events' bindings) and moves the lever. An event sent by a program through SimConnect skips that and goes straight to
  the engine ([a developer's report](https://devsupport.flightsimulator.com/t/xml-key-event-bindings-do-not-intercept-key-events-via-simconnect/8320); FSUIPC's users meet it too). The TBM draws its lever from its input event `ENGINE_Throttle`. SimConnect
  can set those (`SimConnect_EnumerateInputEvents`, `SimConnect_SetInputEvent`, in MSFS 2020's own SimConnect.dll): most likely the way, not tried yet. 2026-12-28.
