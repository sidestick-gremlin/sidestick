# Administrator

Windows keeps programs that run as administrator apart from the others. SideStick never needs it, and a game
run that way can shut SideStick's keys and clicks out. The doctor's "Administrator" line watches both.

## SideStick runs as administrator { #app-elevated }

### "SideStick runs as administrator"

SideStick never needs to run as administrator: not to read your devices, not to feed vJoy, not to press keys.
When a step needs admin rights (turning vJoy on, adding vJoy devices), Windows asks you for that step only.

Close SideStick (its tray icon, then Quit), then start it normally: a double-click on `SideStick.exe`, not
"Run as administrator". If it still says so, check the exe's properties: under "Compatibility", untick "Run this
program as an administrator".

## A game runs as administrator { #game-elevated }

### "Start … normally"

The game in front runs as administrator. Windows then lets no ordinary program send it keys or mouse clicks, so
the keys and clicks your profile makes never reach it. Your joystick's axes and buttons still do: they go through
vJoy, which Windows treats as a real device.

- **Start the game normally**, not as administrator: a launcher set to "Run as administrator" passes it on to the
  game. Check both the game's and its launcher's properties ("Compatibility", "Run this program as an
  administrator").
- **Don't start SideStick as administrator to get around it.** It would work, but a program run that way can change anything on your PC, and we don't want SideStick to be one of those.

**"It may run as administrator"**: Windows didn't tell SideStick. Some games and their anti-cheats hide this. If
your profile's keys and clicks don't reach the game, that's the likely reason: start it normally.

Some anti-cheats also ignore keys sent by any program, administrator or not. If your keys still don't reach the
game, bind your buttons to vJoy buttons instead and set the keys in the game's own options.
