# The checkup { #checkup }

The checkup looks deeper than the doctor's lines: it measures your devices and tests vJoy the way a game uses it.
It takes a few seconds, hands off.

## What it checks

1. **How fast Windows lists your devices.** A slow device or driver can make every start and every plug-in slow.
2. **How steady each device is at rest**, 3 s hands off, compared with its calibration: an axis that shakes more
   than it did can mean a sensor wearing out or a loose connector.
3. **Whether vJoy passes values on to games.** The checkup moves each vJoy device for a moment and reads it back as
   a game would.

Your devices' speed (how many times a second they report) and their noise at rest were measured when you
calibrated them: the checkup compares with those. A device not calibrated yet shows "Not measured yet: calibrate
it" ([Your devices](devices.md#devices-set-up)).

## When to run it

- **Once your setup is done**: the doctor offers it after your devices' calibration. "Later" leaves it as a note on
  the "Checkup" line.
- **When something feels off**: an axis jumpy, a device slow to answer, a game that doesn't see your moves.
- After plugging in a new device, a Windows update or a new USB hub.

Click "Run" on the doctor's "Checkup" line, then "Run the checkup", and keep your hands off your devices until it's
done. **Close your game first**: the checkup moves vJoy's outputs for a moment, the game would see them. While a
game linked to a profile runs, the button stays grayed.

## What its results mean

Each finding shows as a card on the doctor's "Checkup" line:

- **"… reports only 125 times a second"**: slow for a joystick. Try another USB port, straight on the PC rather
  than through a hub.
- **"… doesn't tell Windows when it moves"**: nothing to do. SideStick reads it every millisecond instead.
- **"… shakes 3× more at rest than at its calibration"**: often nothing. An axis without a hard center or with
  soft springs settles a little differently each time. If it keeps showing or the axis feels jumpy, look at the
  device. If all feels fine, calibrate it again: it becomes the new reference.
- **"vJoy 1 doesn't pass values on"**: games won't see that vJoy device either. Restart Windows, check the vJoy
  line, then run the checkup again.
- **"Windows takes 4 s to list your devices"**: a device or a driver slows it down. Unplug the ones you don't use
  and run it again.

"vJoy 2: skipped (another program uses it)": close that program (Joystick Gremlin, a game's tool) to test it.
