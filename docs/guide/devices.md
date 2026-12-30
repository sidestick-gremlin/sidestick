# Your devices

The doctor's "Devices" line looks at the devices your profile uses: are they there, do they stay there, can
SideStick tell them apart, are their axes calibrated.

## The devices' file { #bindings-read }

### "Can't read bindings.toml"

SideStick keeps what it knows about your devices in `bindings.toml`: their names, calibration and LEDs. It can't read the file any more, most
often after a change by hand. The card says on which line and why.

- **"Show in folder"**, open the file with Notepad and fix that line. SideStick reads it again by itself.
- Can't find the mistake? The file before its last change is beside it: `bindings.toml.bak`.
- **"your devices stay as they were"**: you can fly meanwhile, only changes to a device wait.
- **"your devices are unknown"**: SideStick started with the file broken, so it can't switch on until it's fixed.

## Devices online { #devices-online }

### "… missing"

A device your profile uses isn't there: what it drives does nothing. Is it plugged in? Try its cable, another USB
port, then unplug it and plug it back in.

- **Orange**: it left a moment ago (a loose cable, a hub waking up). It often comes back by itself.
- **Red**: it's been gone a while or was missing at the start. You can still switch on: "Switch on anyway" runs the
  rest of your profile without it.

**A device you don't always plug in** (pedals you leave in a drawer, a button box for one game)? Click "Make it
optional…": it takes you to the device's card on the home screen, where you tick "Optional". Then, when it's
missing, SideStick switches on without asking, and the doctor keeps a gray note: "It's optional: the rest works
without it." If it drops out while you play, you still get a notice: that one you didn't choose.

### "… out of sight: see HidHide"

Your devices are plugged in, but HidHide hides them from SideStick. The fix is on the doctor's HidHide line:
[SideStick on the whitelist](hidhide.md#whitelisted).

### "Looking for your devices…"

SideStick was just put on HidHide's whitelist: your devices show in a few seconds.

### "Windows didn't list your devices" or "Couldn't finish checking your devices"

Windows itself is stuck: a game or a driver may be holding the devices. SideStick asks again by itself. Closing the
game or unplugging a device and plugging it back in usually frees it; if not, restart Windows.

## Devices steady { #devices-steady }

### "… dropped out … times"

This device disconnected three times or more since SideStick started. Each time, what it drives stops for a moment.
It's almost always the connection:

- Try another USB port, straight on the PC (the ports at the back are often better than the front ones).
- Through a hub? Use a hub with its own power supply or plug the device straight into the PC.
- Try another cable if the device has one that unplugs.

"Got it" hides the card until the device drops out again.

### "Windows didn't list your devices … times this session" or "Your devices didn't answer … times this session"

Three times or more since SideStick started or for 9 seconds or more in all, Windows didn't list your devices or
reading their details hung. A game or a driver may be holding them:

- Close the game or the program that may hold them, or replug a device.
- If it keeps on, restart Windows.

"Got it" hides the card until it happens again.

### "One like … is plugged in" { #which-device }

A device is plugged in that may be one SideStick knows, but something about it isn't the same: its software renamed it or changed
its buttons, or it has no serial number and moved to another USB port while you have two like it. SideStick doesn't guess. Its card on home asks:
**One like it is plugged in → Is it this one?** (SideStick switched off).

1. Move the device: its card in the window moves with it.
2. Read what differs, then say which one it is, or **A new device**.
3. **Done**. A device you know keeps its mappings, LEDs and calibration. A new one gets a card of its own.

A wrong pick: the cog menu (⚙ on its card), **Not this device…** or **Not a new device…**, and the window asks again.

## Devices told apart { #devices-distinct }

### "… identical …"

You have two devices of the same model (two identical sticks, say) and SideStick can't tell which one is which:
they don't report a serial number of their own. SideStick could mix them up, your left stick acting as the right
one. Each one's card on home says so too: "Identical twin: tell them apart".

- **Red**: one of them drives a part of your profile it can't run without, so SideStick can't switch on until it
  knows which one is which.
- **Orange**: it can wait.

**Tell them apart…** (on the doctor's card, on a twin's card or in its cog menu ⚙; SideStick switched off) opens a window with the twins side by
side, each in its color:

1. Move a stick or press a button on one of them: its card lights up.
2. Say which one it is: pick its name in its list (the other one takes the other name), or type a name when they
   still share the device's own name, then press Enter.
3. Do the same for the next one if there are more, then **Done**.

Your mappings follow the names: the profile's "Left" stick is the one you named Left. Each device keeps its own
calibration and health. **Cancel** changes nothing.

SideStick remembers them by the USB port each one is plugged into. Plug one into another port and it asks again.
**Swap both cables and it can't notice**: run it again from a twin's cog menu (⚙ on its card), **Tell them apart…**.
That's also how to fix a wrong pick: there's no undo, running it again takes a few seconds.

**One of them is new to SideStick?** This window only knows the ones it has seen before. Plug the new one in alone first: its
question on home, [Which device is this?](#which-device), has "A new device".

If they have LEDs SideStick drives, those stay unlit until they're told apart, unless SideStick could pair them
by itself.

## Devices set up { #devices-set-up }

### "Axes to calibrate: …"

SideStick needs to measure each device's axes once: where each one rests, how far it really goes and how steady
it is. It takes a few minutes per device and you do it only once: the result belongs to the device, for every
profile.

Click "Calibrate" on the card (SideStick must be switched off), then follow the four moves on screen:

1. **Hands off**: don't touch anything for a few seconds.
2. **To the limits**: every axis all the way, a few times. The twist, the sliders and the mini-stick too.
3. **Let go from each side**: push each axis to one side and let it go, three times on each side. An axis that
   stays where you leave it (a throttle) is fine: push it and leave it.
4. **Around the rest**: small slow moves back and forth through where each axis rests.

Then SideStick shows what it found and what it suggests, axis by axis. Change what you want ([below](#tweaking-the-results)),
then "Apply" ("Apply all suggestions" takes them all as they are).

**Why it matters.** SideStick builds on what it measures: where your stick really rests, so it doesn't drift; its
real travel, so you get all of it; how much it shakes at rest, so it can tell you later if a sensor starts to wear
out.

**Before you calibrate: your device maker's app.** A deadzone, a curve or smoothing set in the maker's app hides part
of the travel from SideStick or slows it down: SideStick can't undo that. Our advice: in the maker's app, set
deadzones to off or 0, curves to linear and smoothing off. Make no extra buttons there either (a lever position as a
button of its own): SideStick's zones do that. Keep that app for firmware updates only: a firmware
update can wipe its settings, extra buttons included. If SideStick spots a deadzone set there during the calibration,
it tells you.

### Tweaking the results { #tweaking-the-results }

For each axis, SideStick shows what it measured and its guesses. All of them are yours to change:

- **What kind of axis it is**: "springs to the center" (a stick), "springs to an end" (toe brakes) or "stays where
  left" (a throttle). SideStick guesses it from the moves; click another if it guessed wrong.
- **The rest zone**: the small range around where the axis rests, read as the rest, so the axis doesn't drift. Drag
  its edges to make it wider or narrower (Ctrl + mouse wheel zooms in on it).
- **A detent** (a notch in a throttle's travel): "Add a rest zone" puts one in the middle of the travel; drag it
  onto the detent. The axis holds one value there. "Remove the rest zone" takes it away.
- **These two say where the axis rests**, so where it goes when you switch off or if its device drops out: a throttle goes
  back to 0 %, a stick to its middle. **A throttle with a reverse** rests in its middle: add a rest zone there. "Apply",
  and everything you mapped on that axis follows, in every profile.
- **A shaky axis**: SideStick may suggest ignoring the smallest changes, as much as the axis shakes at rest (a
  little less precision, no lag). A stick with soft springs and no hard center sways at rest, which isn't shaking:
  if yours does, untick it.
- **An axis you don't use** (or that didn't move enough to be measured): "Skip this axis". The device's card then
  stays yellow, as a reminder; "Don't skip" brings it back.

### Calibrating again { #calibrating-again }

"Calibration…" in the device card's cog menu (⚙), any time SideStick is switched off:

- It opens on your saved setup: tweak it as above, then "Apply".
- "Capture again" runs the four moves again. Tick only the axes you want to redo (a pedal you repaired, a twist
  that feels off): the others keep their results. None ticked: every axis.

## Your device's health { #device-health }

Each device card has a stethoscope at its bottom right, next to the cog: the device's own health, apart from your setup.

- **Gray**: not calibrated yet. With nothing to compare with, the device isn't watched.
- **Green**: healthy. Hover it for a summary.
- **Yellow** or **orange**: something to look at.
- **Crossed out**: you chose "Ignore its health".

A click opens the device's file: what its calibration measured (how fast it reports, how much it shakes at rest), its connection and its last 10 sessions.

### "… sent … spikes this session"

An axis jumped to its end for a single reading and came straight back: a glitch in the device, not your hand. You rarely feel one in game, but a zone or a mode switch on that axis can trigger. After 3 in a session, SideStick tells you (an orange notice, in game too, without a sound).

In the device's file, each issue has a small switch (SideStick switched off):

- **Filter spikes**: a big jump waits for the device's next reading. Back at once, it's dropped; still there, it passes, a few milliseconds late. Your normal moves aren't delayed.
- **Ignore**: it's no longer counted.
- **The middle**: nothing, as at first.

Either way the issue counts as handled. Spikes are the first issue SideStick watches for: others come with updates, often found thanks to your reports. When we know them, the file also says the likely cause and the lasting fix (a firmware update, the maker's support). "Ignore its health", at the bottom of the file, stops watching that device altogether: some models are known to be noisy.
