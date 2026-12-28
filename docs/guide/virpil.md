# Virpil { #virpil }

What we know about Virpil's devices with SideStick, from our own devices: an MT-50CM3 stick, a WarBRD with a
VPC Flnkr grip, a VMAX Prime throttle and an ACE-Torq rudder. Each tip says when we saw it and on which firmware:
firmware changes, and what's true today may not be tomorrow. Seen something we missed, or something that changed?
[Send us a report](report.md): this page grows with you.

SideStick knows Virpil's LEDs: a color per LED, per mode, per button ([LEDs](leds.md)).

## Set up VPC's software for SideStick { #virpil-vpc-setup }

Let SideStick shape your axes, not both. In VPC's software (VPC Configuration Tool), on every device:

- **Deadzones off, curves linear, smoothing off.** SideStick's calibration measures where each axis rests and how
  far it goes, then sets its rest zone to fit ([Your devices](devices.md#devices-set-up)). A deadzone in VPC hides
  that from it: inside the deadzone, the axis reads exactly the center and nothing else.
- **"Dynamical Deadband" at 0.00 on every axis.** VPC's default profiles put 0.50 on every mini-stick (seen again
  after firmware `VPC-JOY-20261027`, 2026-11-27): a hidden deadzone that makes small moves come out in jumps.
- **No extra buttons made in VPC** (a lever's position as a button of its own): a zone in SideStick does the same
  and isn't lost at the next firmware update.
- **In the "LED" tab, no LED tied to a button.** The device then repaints its LEDs by itself when you press that
  button, over SideStick's colors: your colors look lost at a mode switch. (2026-11-27.)

On each axis, **"SAVE"** at the bottom of the page keeps that axis's settings, but only in VPC's software: nothing
reaches the device yet. When you're done with every axis, click **"SAVE VPC DEVICE"** at the top: it writes them all
into the device. The device drops
out for a few seconds meanwhile, and SideStick waits for it.

![VPC's AXIS page: smoothing, the three deadzones, Dynamical Deadband and the sensitivity curve, all off; then SAVE VPC DEVICE](img/vpc-axis.svg)

Then calibrate each device in SideStick. VPC's software can stay installed: keep it for firmware updates and close
it before you play ([The maker's LED tool](leds.md#led-vendor-tools)).

## Encoders that miss clicks { #virpil-encoders }

Turn an encoder fast and some of its clicks get lost? In VPC's software, look for its **"encoder delay"**: it's 100 ms by
default, too slow for a fast turn. **Set it to 20 ms or none at all**, then save to the device.

## Updating the firmware { #virpil-firmware }

A firmware update resets your VPC profiles, so:

1. **Before**: export each device's profile in VPC's software. With `VPC-JOY-20261027`, the old exports didn't load
   on the new firmware ("not compatible"): keep them anyway, to read your settings back by hand.
2. **Quit SideStick** while you flash.
3. **After**: calibrate every device in VPC first, then set it up again as above. The new defaults bring back
   deadbands, and extra buttons made in VPC are gone.
4. **Back in SideStick**: press a few buttons you know on each device (the actions page lights them up), then
   calibrate each device again.

Step by step, with what to expect: [Updating my Virpil devices' firmware](../RECIPES.md#updating-my-virpil-devices-firmware).

## Good to know { #virpil-notes }

- **A VPC save makes the device drop out for a few seconds** (about 5 s on the WarBRD). SideStick waits
  9 s before counting a device as gone: what it drives is released meanwhile, and everything picks up where it was
  when it's back.
- **The ACE-Torq rudder reports full deflection for about half a second after it powers up** (2026-11-17). SideStick
  waits about 1 s after a device comes back before using it, so your game never gets full rudder at a replug.
- **A mini-stick can jump to its end for a moment**, now and then: one report at the very end, back at center the
  next. Seen on the WarBRD's grip after `VPC-JOY-20261027` (2026-11-27): a burst, quiet after a recalibration in VPC,
  then back (31 in a 27-minute session the same evening). We've asked Virpil's support. SideStick notices it and
  offers to filter it out: the stethoscope on the device's card.
- **Virpils report only when something changes.** A still throttle sends almost nothing, a stick a few hundred
  reports a second from its sensors' tiny moves. So SideStick shows how fast a device reports while moving ("every
  2 ms"), not a rate, which would only say how much it moved.
