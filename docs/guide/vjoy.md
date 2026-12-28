# vJoy

vJoy makes virtual game controllers: devices that exist only in Windows, with no hardware behind them. SideStick
reads your real devices, applies your profile and sends the result to vJoy's devices. Your game sees the vJoy
devices and you bind those in it.

vJoy is free. SideStick recommends the maintained vJoy, by BrunnerInnovation; the original vJoy, abandoned, works
too ([The maintained vJoy](#vjoy-fork), below).

## vJoy installed { #vjoy-installed }

### "vJoy isn't installed"

Nothing reaches your games without vJoy.

1. Open [vJoy's releases page](https://github.com/BrunnerInnovation/vJoy/releases).
2. Under the latest release, download the installer (the `.exe` file) and run it. Windows' admin prompt asks you
   first.
3. Follow the installer to the end, then come back to SideStick: the doctor checks again by itself.

### "vJoy is disabled"

vJoy is installed but switched off. Click "Turn vJoy on" on the card and answer Windows' admin prompt. vJoy's
driver restarts, which takes a few seconds.

- If a game is running, close it first: it would lose its vJoy devices during the restart.
- If the card says "That didn't turn it on", do it by hand: open vJoy's configuration tool ("Configure vJoy" in the
  Start menu) and tick "Enable vJoy", a small box in its bottom-left corner. It's easy to miss.

![vJoy's configuration tool: the "Enable vJoy" box, bottom left](img/vjoy-enable.svg)

### "vJoy is half installed"

vJoy's parts aren't the same version (the card names both): an install that went wrong or two versions mixed.
Install vJoy again, as above, over what's there.

### "vJoy didn't answer"

vJoy's driver may be stuck. SideStick asks again by itself. If the card stays, restart Windows: that usually frees it.

## The maintained vJoy { #vjoy-fork }

### "The old vJoy …"

You have the original vJoy, abandoned for years. It works with SideStick, so this card is orange, not red. The
maintained vJoy is still kept up to date and signed for Windows 10 and 11: if something breaks with a Windows
update, it's the one that gets fixed.

To switch, install the maintained vJoy over the old one ([vJoy installed](#vjoy-installed), above). Know before you
do: **the install resets vJoy's devices** to a single one. SideStick's pre-map sets up again what your profiles
need, but games bound to your old vJoy devices may lose those bindings. Check them in game afterwards.

## vJoy being changed { #vjoy-changing }

### "vJoy is being changed"

SideStick is changing vJoy for you (from the pre-map or "Turn vJoy on") and vJoy's driver is restarting. Wait: it takes a
few seconds. Switching on waits until it's done.

If it takes over a minute, SideStick keeps waiting until vJoy's change ends. If it never does, restart Windows.

## vJoy free { #vjoy-free }

### "… is using vJoy …"

Another program is feeding that vJoy device: Joystick Gremlin, a game's own tool or another remapper. Only one
program can feed a vJoy device at a time.

- **Red**: your profile uses that vJoy device. Close the other program to use this profile.
- **Yellow**: your profile doesn't use it, but two programs feeding vJoy at once can clash. Better close it.

The card names the program when vJoy says which one it is.

## vJoy devices that fit { #vjoy-fits }

### "vJoy … isn't set up" or "vJoy … is too small"

Your profile sends to a vJoy device that doesn't exist or lacks axes, buttons or hats the profile needs (the
card lists them).

Click "Open the pre-map" on the card. The pre-map shows what's missing; "Let SideStick do it" sets up the missing
or too small vJoy devices for you. Before it starts, it tells you what will happen:

- Windows' admin prompt asks you first, for this step only.
- vJoy's driver restarts, so every vJoy device disappears for a few seconds: close your games first.
- Games bound to those vJoy devices may lose their bindings: check them in game afterwards.
- vJoy's setup is saved first in `Documents\SideStick backups`, the way back.

SideStick only ever adds vJoy devices or makes them bigger, never smaller. A vJoy device marked "Leave alone" in
the pre-map is never changed.

You'd rather do it yourself? "Open vJoy's settings" in the pre-map opens vJoy's own tool; SideStick reads the vJoy
devices again when you close it.

## vJoy steady { #vjoy-steady }

### "vJoy didn't answer … times this session"

vJoy stopped answering three times or more since SideStick started or for 9 seconds or more in all. Each time, nothing
reached your games until it answered again. Its driver is probably stuck:

- Restart Windows: it usually frees it.
- If it keeps on after a restart, install vJoy again (see [vJoy installed](#vjoy-installed)).

"Got it" hides the card until vJoy stops answering again.

## My game mixed up my vJoy devices { #vjoy-swap }

*After a Windows update, a replug or a game update (Star Citizen does it), the game sees the left stick where the right one was: every binding lands on
the wrong stick.*

Games like Star Citizen number the vJoy devices, not your sticks; Windows or the game can change that order.
Swap which vJoy device each stick feeds and the game sees them back where they were:

1. Switch off, then click "Pre-map" on the home screen.
2. Put the two sticks on each other's vJoy device, then "Do it".

Everything a stick does goes with it: its curves, zones, modes and macros stay as they are, its axes and buttons
keep their numbers. Only the vJoy device they land on changes. Devices sharing a vJoy device move together (a rudder
sharing the left stick's goes with it). Ctrl+Z on the home screen undoes the whole swap.

No need to rebind anything in the game.
