# LEDs

Some devices have LEDs that SideStick can light: a color per button, per mode, a blink when something happens.
Today SideStick knows Virpil's devices, Sony's DualSense and the [Loupedeck Live](loupedeck.md); more makers come with updates, often thanks to you
([below](#led-interfaces)).

None of this is needed to play: a device's LEDs are extra. The doctor's "LEDs" line only shows what's worth a look.

## What shows on an LED { #led-order }

Several things can want the same LED. The one highest in this list shows; when it stops, the one under it shows
again:

1. **App signals**: what SideStick shows above everything else, on all of a device's LEDs, such as "Inputs held"
   (an orange slow blink, while you [tune by feel](first-profile.md#hold-inputs)). Set in the **App signals** tab (the cog at the top right; F3 too).
2. **Your buttons' [LED actions](led-actions.md)**: a button that lights an LED (its own or any other) or a group of LEDs when
   pressed or keeps them lit. An action aimed at one LED wins over one aimed at its group. A button still at work in
   the current mode keeps its LEDs over the mode's colors.
3. **The current [mode's colors](modes.md#leds)**: a mode held over the base one first, then the base mode, then the modes it
   comes from.
4. **The device's own colors**: the ones set in its LED setup, the same in every profile.
5. **Nothing set**: the LED keeps the color the device gave it.

**When you switch on**, SideStick reads where every switch on your devices already sits before it lights
anything: a mode held by a switch comes on at once and every LED shows what it should for that position (Master Arm
already flipped: its LEDs lit). Nothing to flick once to set the lights straight. The same happens when you change
profiles, edit while switched on or a device comes back.

**Too bright at night?** One [brightness](brightness.md) for all the devices that can follow.

When SideStick switches off or quits, your device's own colors (the maker's) come back: SideStick never writes
its colors into the device.

## LEDs set up { #leds-set-up }

### "LEDs to set up: …"

SideStick can drive this device's LEDs but doesn't know where they sit on it yet. Show it once: the result belongs
to the device, for every profile.

Click "Set up" on the card (or "Set up LEDs" in the device card's cog menu, ⚙), then "Find my LEDs":

1. SideStick lights 7 LEDs on the device, each in its own color; the rest are off.
2. Drag each color you see onto the drawing, where it sits on your device.
3. "Next" lights the next 7, until "Done".

Then you can name each LED ("Gear"), group several (a group lights together) and give them their colors: the
device's own colors, under every profile and mode. A click on an LED in the drawing makes it blink on the device, so
you know which one it is.

Some devices come with their LEDs already placed (the DualSense, the Loupedeck Live): nothing to find.

**A device with no LEDs** that SideStick asks about anyway? "This device has no LEDs" in its LED setup: it isn't
asked again.

## The maker's LEDs { #led-interfaces }

### "…: unknown LEDs"

SideStick doesn't know this maker's LEDs yet. It can't tell whether your device has some: many devices use the
same channel for their settings or firmware. If yours has LEDs, you can help add them in a future update:

- "Help us add it…" opens "Share the details of …": the device's name, its USB numbers, its firmware version and a
  technical description of what it can receive. Nothing personal. You see all of it before it goes. "Send by
  email" opens a new email addressed to us with the details on your clipboard: paste them (Ctrl+V) and send. Or
  "Copy" them, to send another way.
- "No thanks": SideStick won't ask again. The card stays as a note, with "Help us add it…", if you change your
  mind.

SideStick never tries out a device it doesn't know by sending it test commands: on many devices, the same channel
updates the firmware.

## The maker's LED tool { #led-vendor-tools }

### "… running"

Your device maker's own LED tool is running (Virpil's, for instance). It sets the LEDs too: the last one to write
wins, so the colors may flicker or come out wrong. Close it to let SideStick set them.

The card shows only when your profile or a device's own colors use LEDs. Keep the maker's tool for firmware updates
and close it before you play.
