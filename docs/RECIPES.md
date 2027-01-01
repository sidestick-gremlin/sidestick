# Recipes: how do I…?

Real cases where the right way to set up SideStick wasn't obvious at first, each with the simple answer. Most
came up while testing on real sticks; more are added as they come up.

The snippets are pieces of a profile file (TOML). Device IDs are placeholders: `…0001` is a stick, `…0002` a
throttle. Yours come from `sidestick list` (the `bound:` line). Check a profile with `sidestick check
my-profile.toml`. Every setting is shown in [examples/profile.toml](examples/profile.toml); commands are in
[COMMANDS.md](COMMANDS.md).

**Being rewritten**: soon each recipe starts in SideStick itself, the file only after. For now most of them show
the profile file.

Zones, modes and merges are written with a short ID, `"z1"`, `"m1"`, `"mg1"`, next to their name: whatever points
at one (a stack, a switch, a condition) uses the ID, so renaming one changes just its name. The app gives the IDs
when you add things in it; in a hand-written file pick any number not used yet in that profile (`"m0"` is the
built-in Default mode).

One thing to know first: **an input can do several things at once.** Its stack is a list of actions, run top to
bottom: send a click, hold a vJoy button, switch a mode, all from the same button. A mode switch is always the
last one. Each mode can have its own stack for the same input.

## Switches and in-game toggles

### A switch holds a mode and the game has its own toggle for the same thing

*Star Citizen: the stick's on / off switch should hold our Missile mode (so the trigger fires missiles), but
Star Citizen switches its own missile mode with a toggle (one press on, one press off).*

- A **click on both ways** (`pulse = "both"`) to one vJoy button, bound to the game's toggle: each flip of the
  switch is one press for the game, so its toggle follows the switch.
- A **temporary switch** to Missile, last in the stack: the mode is on while the switch is on.

```toml
[[mode]]
id = "m1"
name = "Missile"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 25 }

[[stack.action]]
to = { vjoy = 1, button = 1 }   # bound to the game's missile-mode toggle
pulse = "both"

[[stack.action]]
switch = { temporary = "m1" }
```

The catch: if the switch is already on when the app starts, our Missile mode is on at once (we follow the
switch), but no click is sent: the app can't know the game's state. If the game disagrees, flip the switch off
and on once.

### A flip switch drives an in-game toggle (landing gear)

*The game expects one press to lower the gear and one press to raise it; the throttle has a 2-position switch.*

A click each time the switch moves: the game sees one press per flip and the gear follows the switch. A quick
flip back while a click is still going isn't lost: the second click comes right after.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", button = 8 }

[[stack.action]]
to = { vjoy = 2, button = 8 }
pulse = "both"
```

### The game has separate "on" and "off" bindings

*"Gear down" and "gear up" are two bindings in the game.*

Two actions on the switch: a click on press to one vJoy button, a click on release to another. No need for
anything cleverer: each binding gets exactly the press it expects and they can't get out of sync.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", button = 8 }

[[stack.action]]
to = { vjoy = 2, button = 8 }   # gear down
pulse = "press"

[[stack.action]]
to = { vjoy = 2, button = 9 }   # gear up
pulse = "release"
```

### A switch that rests "on" (a safety cover)

*The cover's button is pressed while the cover is closed; the game wants a button pressed while it's open.*

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", button = 9 }

[[stack.action]]
to = { vjoy = 2, button = 9 }
invert = true
```

If the device is offline, the output is released, inverted or not.

### A three-position latch whose last position lets go of the middle one

*Virpil Constellation Alpha: its latch has three positions, each a button held while the latch is there: out (button
21), in (22), pressed (23). The game should see "in" held while the latch is pressed too, but pressing it releases
22, with a short gap before 23.*

Don't read the middle position: read "not out". **Out, inverted**, to the "in" output: it stays held from the moment
the latch leaves "out", through "in" and "pressed": it lets go only when the latch is back out. No gap, nothing to
get out of step. "Pressed" goes to its own output as it is. The "in" button itself isn't needed.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }   # out

[[stack.action]]
to = { vjoy = 1, button = 22 }   # the game's "in": held unless the latch is out
invert = true

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 23 }   # pressed

[[stack.action]]
to = { vjoy = 1, button = 23 }
```

The same idea works for any switch that releases one position on its way to the next: find the position that is
held exactly when the output should *not* be and invert it.

### The game misses short clicks

A click is 90 ms by default. To make every click longer, in all your profiles: the cog, Settings, Default times, "Button press". For
one button only:

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", button = 8 }

[[stack.action]]
to = { vjoy = 2, button = 8 }
pulse = "both"
pulse_ms = 200
```

### A detent that only sends clicks, but the game wants a held button

*Some detents send one click going in and one click going out. The game wants a button held while the lever is
in the detent.*

Don't use the clicks: read the lever's position instead, with a **zone** (next recipe). A zone's button is held
while the lever is inside it, so it can't miss a click or get out of step.

### The afterburner detent as a held button

*Past the detent at 80 %, the game should see "afterburner" held.*

A **zone** on the throttle axis, then a stack for the zone's button. In the file, `in` is always in % of the
axis's travel, from its low stop (0 %) to its high stop (100 %), whatever the axis is: `[80, 100]` is the last 20 %
before the high stop. The app shows it the way the axis reads: on this throttle (0 % at rest), 80 … 100 %; on a
stick, -100 … 0 … 100.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }
range = "one-sided"

[[stack.action]]
zone = { id = "z1", name = "Afterburner", in = [80, 100] }

[[stack]]
from = { zone = "z1" }

[[stack.action]]
to = { vjoy = 2, button = 20 }
```

The zone's button is a full button: `pulse = "press"` for one click as you pass the detent, a temporary mode
while the lever is past it, anything. It lets go only a little past the edge, so it doesn't flicker there.

### The throttle reads full at idle (its zone is on at rest)

*With the lever at idle, the game sees full throttle and the afterburner zone is already on.*

Some throttles and levers report their rest position at the **high** end of the
axis. Tell SideStick with `invert = true` on the axis action: the output then starts at rest and the app
shows zones and conditions from the rest stop too (0 % at idle, 100 % at full). In the file they stay in % from
the low stop, which is full here: the last 20 % before full is `[0, 20]`.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "rx" }

[[stack.action]]
to = { vjoy = 2, axis = "rx" }
range = "one-sided"
invert = true

[[stack.action]]
zone = { id = "z1", name = "Afterburner", in = [0, 20] }

[[stack]]
from = { zone = "z1" }

[[stack.action]]
to = { vjoy = 2, button = 20 }
```

`sidestick monitor` shows it: at rest, the axis sits at +1 instead of -1. With `invert = true`, `check` says
`"Afterburner" 0 to 20 % of travel, shown 80 to 100 % (one-sided, resting at the high stop)`.

### A mode by throttle position

*Below 10 % of throttle, the stick should switch to a "Landing" set of buttons.*

A zone at the bottom of the travel and a temporary switch on its button. This throttle has no axis action
here to say it's one-sided, so the zone says it:

```toml
[[mode]]
id = "m1"
name = "Landing"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
zone = { id = "z2", name = "Low throttle", in = [0, 10], range = "one-sided" }

[[stack]]
from = { zone = "z2" }

[[stack.action]]
switch = { temporary = "m1" }
```

Then give the stick's buttons a stack with `mode = "m1"` (Landing). Conditions can read a zone directly as well:
`when = [{ zone = "z2" }]`.

### One mode held by two inputs

*"Precision" should be on while the gear lever is down or while the throttle is low, either of them.*

Give each input its own temporary switch to the same mode. The mode stays on while either one holds it, and ends
when the last one lets go:

```toml
[[mode]]
id = "m1"
name = "Precision"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
zone = { id = "z2", name = "Low throttle", in = [0, 15], range = "one-sided" }

[[stack]]
from = { zone = "z2" }

[[stack.action]]
switch = { temporary = "m1" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", button = 12 }

[[stack.action]]
switch = { temporary = "m1" }
```

### A detent at another place in each mode

*Afterburner from 90 % in Default, from 80 % in Combat.*

Copy the throttle's stack into the mode (`mode =` Combat's ID) with the other zone range, keeping the zone's ID: it's
the same zone, with its own range in each mode.

## Buttons with more than one job

### Tap for one thing, hold for another

*One button: a tap cycles targets, holding it does something else.*

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }   # tap: a click when you let go
press = "short"

[[stack.action]]
to = { vjoy = 1, button = 2 }   # hold: held from 300 ms until you let go
press = "long"
```

The catch: the tap only fires when you let go, because until then it could still become a hold. A button with
no `press = "long"` action isn't delayed. The 300 ms are yours to change for every button: the cog, Settings, Default times, "Long
press". `press_ms` changes them for one action (advanced).

### Each press turns it on, the next one off

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 29 }

[[stack.action]]
to = { vjoy = 1, button = 3 }
toggle = true
```

It starts off. If the game has its own toggle, you don't need this: send the plain button and let the game
toggle.

### A modifier ("shift") button

*While the pinky button is held, the trigger does something else.*

No special "combo" setting. Two ways, both built in:
- **A condition**, for one or two buttons: the trigger's second action only runs while the pinky is held (and
  the first one only while it isn't).
- **A temporary mode**, when many buttons change: the pinky holds a mode and each button that changes gets a
  stack in that mode.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", button = 4, not = true }]

[[stack.action]]
to = { vjoy = 1, button = 20 }
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", button = 4 }]
```

A press stays with the action that got it: letting go of the pinky while the trigger is held doesn't jump to
the other action.

### One input to several outputs, several inputs to one output

- One button to two vJoy devices: two actions in its stack.
- Two buttons to the same vJoy button: one stack each, same `to`. The vJoy button is pressed while either is.
- Two axes to the same vJoy axis: the last one in the profile that's live (its device online, its conditions
  true) drives it.

## Keyboard and mouse

### A game action that only has a keyboard binding

*The game won't let you bind "map" to a joystick button, only to a key.*

Send the key instead of a vJoy button. Letters are the keys as printed on **your** keyboard; F1, Ctrl, Num5,
Space, arrows… are the same on every keyboard. Everything a button can do works: a click, a toggle, a long
press.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 6 }

[[stack.action]]
to = { key = "M" }
```

In the app: the action's editor shows a keyboard in your layout: click the key and up to two modifiers (left and
right apart). While the app is Off you can also press them on your own keyboard and let go. A modifier alone
works too (LCtrl, RShift). A combination: `to = { key = "LCtrl+F1" }` (the modifiers go down first and come up last). A mouse button:
`to = { mouse = "right" }` (left, right, middle, back, forward). The wheel: `to = { mouse = "wheel-up" }`, one
step per press.

The catch: when the profile is linked to a game, keys only go to that game while it's in front, so nothing
gets typed into Discord when you alt-tab. And if the game runs as admin, Windows won't let the keys reach it:
`run` says so and vJoy buttons still work.

Can't type anywhere while the app is On? A key on an input that stays pressed (a switch left on, a button held) is
held all that time and in a profile linked to no game it goes to every program: a held Alt or Ctrl turns every
letter you type into a shortcut. Link the profile to its game or put that key on a push button.

### A key while the throttle is past a detent

A zone's button can send keys like any button:

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "rx" }

[[stack.action]]
to = { vjoy = 2, axis = "rx" }
range = "one-sided"

[[stack.action]]
zone = { id = "z1", name = "Boost", in = [90, 100] }

[[stack]]
from = { zone = "z1" }

[[stack.action]]
to = { key = "LShift" }
```

## Macros

Everything here is done in the app, in the macro editor. The snippets show what the app writes in the profile file;
you don't need to write them yourself.

### One button does a sequence

*Lower the gear, wait, then turn the landing lights on with Shift+L.*

On the button's stack, **+ Add → Macro**: the macro editor opens. **Add entry ›** › **Key**, then pick
what it presses: G. **Add wait** and type 500 ms. **Add entry** twice more: LShift and L. Drag L onto LShift: it
reads "LShift, held while:" with L under it, so Shift is held while L is tapped. **▶ Try it** plays it dry, each
step lighting up in its own time, nothing sent. Rather press the keys yourself? **● Record** (while Off) turns each
press into a step.

A step taps its key for 90 ms, then leaves a short release before the next. A time shown faint is the default, set in the cog's
Settings, Default times; type one to make it this step's own.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 14 }

[[stack.action]]
steps = [
  { key = "G" },
  { wait_ms = 500 },
  { down = { key = "LShift" } },
  { key = "L" },
  { up = { key = "LShift" } },
]
```

A macro always runs to its end and pressing its button again while it runs does nothing. Steps can also tap a
vJoy button (`{ vjoy = 2, button = 30 }`), a mouse button (`{ mouse = "left" }`) or one of your device's buttons
(`{ device = "…", button = 5 }`: that button's stack runs, but not its mode switches).

### Repeat something until told to stop

In the macro editor, on the "On Button 15:" line, pick **repeats** instead of runs once, **every** 500 ms, **until
pressed again**.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 15 }

[[stack.action]]
steps = [{ key = "C" }]
repeat_ms = 500
```

Press once: it repeats every half second; press again: it stops after the current run. **While held** repeats
only while the button is held (`repeat = "held"`); **times: 5** runs it five times (`repeat = 5`). A mode change stops it too and `run`
says when a repeat starts and stops.

## Modes

### The same trigger fires guns or missiles, by mode

A stack with `mode = …` belongs to that mode; in the others, the trigger keeps its normal stack.

```toml
[[mode]]
id = "m1"
name = "Missile"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }   # guns

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }
mode = "m1"

[[stack.action]]
to = { vjoy = 1, button = 2 }   # missiles

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 5 }

[[stack.action]]
switch = { toggle = "m1" }
```

A press keeps going to the mode that got it, even if the mode changes while it's held.

### One button alternates two modes

*Button 7 goes Combat → Flight → Combat…*

One stack per mode, each with a hard switch to the other one.

```toml
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"

[[mode]]
id = "m2"
name = "Flight"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 7 }
mode = "m1"

[[stack.action]]
switch = { hard = "m2" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 7 }
mode = "m2"

[[stack.action]]
switch = { hard = "m1" }
```

`start_mode` goes in the `[profile]` section: the mode the profile starts in (otherwise "Default").

### Keep rolling while I strafe

*My stick rolls the ship. While I hold a button it strafes instead, and the roll I had must go on.*

Give the stick's axis another stack in a mode and hold that mode. Nothing to set for the roll: at a mode change, an axis the new
mode doesn't drive keeps its value.

```toml
[[mode]]
id = "m1"
name = "Strafe"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }   # roll

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }
mode = "m1"

[[stack.action]]
to = { vjoy = 1, axis = "y" }   # strafe

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }

[[stack.action]]
switch = { temporary = "m1" }
```

**The strafe is kept too** when you let go of the button: center the stick first. Forgot? Hold the button again and center it.

To stop the roll instead, put it in the mode too, on something that rests in the middle.

### Hold to change mode, tap to come back

```toml
[[mode]]
id = "m1"
name = "Combat"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }

[[stack.action]]
switch = { hard = "m1" }
press = "long"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }
mode = "m1"

[[stack.action]]
switch = { hard = "m0" }
press = "short"
```

A temporary switch can be on a long press too (the mode starts at 300 ms and ends when you let go). A toggle
switch can't (yet): it takes a plain press.

### A held mode over another held mode (Alt over Missiles)

*In Combat, a latch holds Missiles on. I hold Alt for a moment to change something and when I let go I want to be
back in Missiles, not in plain Combat.*

Nothing to set up: that's how held modes stack. Alt goes on top of Missiles without switching it off, even when they
sit at the same place in the mode tree under different parents. While Alt is held, a button does what Alt says, and
where Alt has nothing for that button, what Missiles says, then Combat. Let go of Alt: Missiles is back, because
its button is still held. The live output window shows which mode each output comes from.

```toml
start_mode = "m3"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Alt"
parent = "m1"

[[mode]]
id = "m3"
name = "Combat"

[[mode]]
id = "m4"
name = "Missiles"
parent = "m3"

# Flight, from Combat (and back: see "One button alternates two modes").
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 7 }
mode = "m3"

[[stack.action]]
switch = { hard = "m1" }

# The latch: held, Missiles is on.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 25 }

[[stack.action]]
switch = { temporary = "m4" }

# Alt, while its button is held.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 10 }

[[stack.action]]
switch = { temporary = "m2" }

# The trigger fires missiles in Missiles; Alt has nothing for it, so it still fires missiles while Alt is held.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }
mode = "m4"

[[stack.action]]
to = { vjoy = 1, button = 2 }

# Button 3 does something else while Alt is held.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 3 }
mode = "m2"

[[stack.action]]
to = { vjoy = 1, button = 30 }
```

A mode switched off by its own button while another one covers it just goes, unseen; and a mode's own sub-modes
held at the time come back with it.

## Axes

### A precision mode for an axis

*While a button is held, the stick's X gets a much softer curve.*

A second action on the same axis, with a condition. Of the actions that are live, the **last** one drives the
output, so the conditional one goes after the normal one. The change is eased both ways (no jump).

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.3 }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.8 }
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }]
```

### Steady aim under stress: a flatter curve that also filters hand jitter

*In a stressful fight, curves alone don't stop the hand's jitter. A switch should turn on a much softer stick
that also smooths the jitter out hard.*

The precision mode above, with smoothing on the conditional action: while the switch is on, that action drives
the axis with its own curve **and** its own smoothing (`smoothing = true`: 150 ms). It keeps following the
stick even while it isn't in charge, so switching it on starts from where the stick really is, eased, with no jump.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.3 }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.9 }
smoothing = true
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", button = 25 }]
```

Smoothing is lag and here that's the point: the stick gets heavier and calmer. A hand's tremor is fast
(around 8 to 12 shakes a second), so 50 to 150 ms already damps most of it; more makes the stick heavier
still. Tune it to taste in game with `smoothing_ms`.

### The throttle should reach 100 % before its stop

*At 80 % of the lever, the game should already see full throttle.*

That's the **end deadzone**: the last 20 % of travel read 100 % and the rest is stretched to fill the range.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }
range = "one-sided"
deadzone = { high_end = 0.2 }
```

### The throttle at idle should already give 12 %

*At 0 % of the lever the game should see 12 % and full lever still 100 %.*

Raise the **start of the curve**. In the curve editor, pick **"edit points"** (a straight line becomes a curve
through its two ends, still straight), then grab its bottom-left end and drag it up to 12 %. Your curve is softer
than that? "Edit points" keeps its shape, and its ends drag up and down the same way. In the file, the ends are points, on 0 … 1 for a one-sided axis:

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }
range = "one-sided"
curve = { points = [[0.0, 0.12], [1.0, 1.0]] }
```

### Full stick should never give more than 80 %

The other way round: the **output limit**. The whole stroke is scaled down (not cut), so full stick gives 80 %.
One value per side if needed: `limit = { low = 0.6, high = 0.8 }` (on the output's sides, what the game sees).

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
limit = 0.8
```

### Pitch up and pitch down need different curves

One curve per side: `low` is the physical low side (stick pushed one way), `high` the other, whatever `invert`
does. Each side is linear or expo; a missing side is linear.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }
curve = { low = { expo = 0.5 }, high = { expo = 0.2 } }
```

A curve through points (`{ points = … }`) can already be different on each side by itself.

### The stick doesn't rest exactly in the middle

*At rest, the twist reads a little to the right, so the game sees a slow drift.*

Put the center deadzone where the stick actually rests: a band `[low, high]` read as the middle. Each side is
then stretched back to its full range. Width 0 (`center = [0.04, 0.04]`) only moves the center.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "rz" }

[[stack.action]]
to = { vjoy = 1, axis = "rz" }
deadzone = { center = [0.02, 0.06] }
```

`sidestick monitor` shows where your axis rests.

### A jittery sensor

`smoothing = true` filters the input, over 150 ms by default; `smoothing_ms` changes it. For a sensor's
jitter, keep it small (here 15 ms): it adds about that much lag.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
smoothing = true
smoothing_ms = 15
```

### A dead axis keeps the device's card yellow

*My panel's Z sensor died: the calibration goes through, Z reads "not calibrated" and the card stays yellow.*

Open the device's Calibration… (the cog on its card), open the axis on the results and tick **Ignore this axis**,
then Apply. An ignored axis no longer turns the card yellow and isn't checked; it shows gray, on the results and on
the actions page. The same goes for an axis you never use. "Skip this axis" is different: it means "not now" and
keeps the yellow as a reminder.

When the capture saw no reading at all from an axis, the results say so ("a dead sensor?"), but never tick Ignore
for you. Untick it any time to set the axis up again.

### The same feel on several axes or in several profiles

*Pitch and yaw should feel the same and the same in every game; changing it once should change it everywhere.*

Make a **preset** from one axis you've tuned and use it everywhere else by its name:

```
sidestick preset make "Soft stick" <profile> --stack 1
```

That writes the preset file and links every axis of that profile with exactly that setup to it. Elsewhere,
use it on an axis with nothing else about the axis next to it (in the app: "Load preset"). In the file, the link
holds the preset's ID (from its file) and its name, so renaming the preset never breaks it:

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }
preset = { id = "3f2b8c1e-5d47-4a9b-9e2f-1c6a0d8b7e41", name = "Soft stick" }
```

Typing it by hand, the name alone works too (`preset = "Soft stick"`): the app finds it by name once and writes its
ID the next time it saves the profile.

Editing the preset file changes every axis using it (`sidestick presets` shows where). To change it for one
profile only, give that profile its own copy: `sidestick preset copy "Soft stick" <profile>`.

The catch: a preset is used as a whole, so an inverted version (same feel, axis mounted the other way) is its
own preset or a copy.

### A precision curve on several axes, all under the same button

*Six axes get a softer curve while button A or B is held; changing the buttons once should change them for all
six.*

In the app: give the first axis its precision curve (the "+" on its curve, then "Load preset") and its condition
("Conditions…"). From then on, every time you add that preset after an axis's normal curve, it gets the same
condition by itself: its curve editor says "same on 6 axes" and editing the condition from any of them changes all.
An axis that needs other buttons: right click its precision curve, "Use its own condition". The same preset added on
its own (no normal curve before it) has no condition; "Same as the other 6 axes" in its right-click menu gives it
the shared one.

In the file, the condition is written once and each precision curve points to it:

```toml
[[shared_condition]]
id = "c5"
preset = { id = "8a1d4e6f-2b3c-4d5e-8f90-a1b2c3d4e5f6", name = "Precision" }
when_any = [
  { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 },
  { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 3 },
]

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.3 }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
preset = { id = "8a1d4e6f-2b3c-4d5e-8f90-a1b2c3d4e5f6", name = "Precision" }
shared_condition = "c5"
```

If an axis's normal curve is deleted (or moved after the precision one), that axis rests centered unless the
buttons are held: its stack says so in yellow, with "Use no condition" to make the precision curve drive it all the
time.

### An LED that shows the precision curves are on

*I want an LED lit while button A or B is held, the same buttons that turn the precision curves on. I used to
switch a mode just for that LED.*

No mode needed: give the condition a **light**. Open the precision curve's "Conditions…", then "+ Light" at the
bottom, beside "Now: …", and pick the LED and its color. It's lit while the condition is true, on any of the six
axes, and goes back to the mode's color when you let go. Any condition can have one: a whole input's, a zone's, an
action's.

In the file, the light sits next to the condition it belongs to:

```toml
[[shared_condition]]
id = "c5"
preset = { id = "8a1d4e6f-2b3c-4d5e-8f90-a1b2c3d4e5f6", name = "Precision" }
when_any = [
  { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 },
  { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 3 },
]
light = [{ targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:1" }], color = "green" }]
```

The light shows only while the axis it belongs to runs: in a mode where that stack isn't used, it stays off.

### One axis as two (a throttle with reverse thrust, a stick as two levers)

*The game wants forward thrust and reverse thrust on two separate axes, but I have one throttle.*

Give each of the two actions a **part** of the throttle, in % of its travel: the upper half drives one vJoy
axis, the lower half the other. Each part counts as a full axis of its own: at rest at its low end, full at
its high end. `invert = true` turns a part around: here the lower half rests at the middle, so the further back,
the more reverse. (The app's "Split" does this for you: each part rests at the split point.)

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }
range = "one-sided"
part = [50, 100]

[[stack.action]]
to = { vjoy = 2, axis = "rz" }
range = "one-sided"
part = [0, 50]
invert = true
```

The split point can be anywhere (`[0, 30]` and `[30, 100]`), in % of the axis's travel from its low stop. On a
stick, the halves are the same `part = [0, 50]` (with `invert = true`) and `part = [50, 100]`: both rest at the
middle, where the stick rests. Each part takes its own deadzone (`low_end`, `high_end`), curve and
limit; a center deadzone doesn't apply to a part.

### Two axes as one (toe brakes as a rudder)

*My pedals have two toe brakes but no rudder axis and the game wants a rudder.*

**Merge** the two brakes into one axis, with `how = "center-split"`: the left brake steers left, the right one
right and both at once cancel out. The merged axis has a stack of its own, like any axis.

```toml
[[merge]]
id = "mg1"
name = "Rudder"
from = [
  { device = "0b1c2d3e-0000-4000-8000-000000000003", axis = "x" },
  { device = "0b1c2d3e-0000-4000-8000-000000000003", axis = "y" },
]
how = "center-split"
range = "one-sided"

[[stack]]
from = { merge = "mg1" }

[[stack.action]]
to = { vjoy = 3, axis = "z" }
```

`range = "one-sided"` says the brakes rest at one end. The other way: `how = "max"` takes the one
pushed furthest. If one of the two is unplugged, the merge
works on the other one. A zone can sit on a merge too and conditions read it like any zone.

### A trim on a knob or two buttons

*Star Citizen has no trim of its own. I want a knob that moves the nose a little and stays there.*

Make the knob an axis. On its device's page, turn the knob to see its two buttons light up (28 and 27 for a Loupedeck's first knob). On button 28's line,
**···** › **Make it an axis with another button…**. It fills **Up**; hold Ctrl and turn the knob the other way to fill **Down**. A press of the
knob makes a good **Reset**: click its red record button, then Ctrl + press the knob. Turn the knob there and watch **Try it**: slide **Step** until it feels right. **Done**.

The knob is an axis now: **+ Add** gives it a curve, a zone or an output, as any axis. It starts in the middle at each Switch on, stops at both ends
and stays where it is when you change mode or a cable comes loose for a moment.

Then on the stick's axis, click the **+** on its output's line and pick **Trim**. Hold Ctrl and turn the knob to fill **Moved by**. Turn it and watch the whole
line move: up, the nose goes up and stays there. **Maximum** says how far it goes, **Inverted** is for a knob that turns the wrong way.

```toml
[[stepped_axis]]
id = "sa1"
name = "Pitch trim"
up = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 28 }
down = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 27 }
reset = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }
clicks = 100

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack.action]]
trim = { vjoy = 1, axis = "y" }
max = 30
by = { stepped_axis = "sa1" }
```

`clicks` is how many it takes from one end to the other: more is finer. In a mode where the knob should be plain buttons again, click its green button on
the line, then **Off in this mode**: the trim keeps its value meanwhile.

A knob trims one axis: pitch and roll need one each. Any spare axis of your devices does as well as a knob: then leave the first step out.

### A stick stronger or softer, from a knob

*I want more or less out of my stick while flying: full power earlier in a dogfight, gentle for a landing.*

First [make the knob an axis](#a-trim-on-a-knob-or-two-buttons), or use any spare axis of your devices. Then on the stick's axis, click the **+** on its
output's line and pick **Saturation**. Hold Ctrl and turn the knob (or move the axis) to fill **Moved by**. Turn it and watch the graph bend: up, full comes earlier; down, the
whole stroke gives less; in the middle, your curve alone. **Maximum** says how far it goes.

The same knob for the other axes: **Save as preset**, then on each of them **+** › **Saturation** › **Load preset**. The knob comes with it.

```toml
[[stepped_axis]]
id = "sa1"
name = "Strength"
up = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 28 }
down = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 27 }
reset = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }
clicks = 100

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { expo = 0.3 }

[[stack.action]]
saturation = { vjoy = 1, axis = "x" }
max = 30
by = { stepped_axis = "sa1" }
```

Both ways count from where the axis rests, so a throttle stays at idle when you turn the knob. A zone doesn't follow: one at 90 % of a lever stays at 90 % of the lever.

### Presets for a knob, on its click

*My saturation knob has two places I always come back to: one for combat, one for landing. I want them on its click and the knob to stay precise in between.*

On the knob's click, **+ Add** › **Cycle**. **Add row ›** › **Axis**, hold Ctrl and turn the knob to fill **Axis**, then type the place in **Set to**: 21. The same again for -15
and 0: the axis and the last place are filled already. Delete the two rows the cycle came with. Each click goes to the next place and the knob goes on from there.

To put it back at 0 from anywhere, **+ Add** › **Set an axis to…** on the same button: the knob again, 0 % and **long press**.

```toml
[[stepped_axis]]
id = "sa1"
name = "Saturation knob"
up = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 28 }
down = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 27 }
clicks = 100

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }

[[stack.action]]
rows = [
  { steps = [{ set_axis = { stepped_axis = "sa1", to = 21 } }] },
  { steps = [{ set_axis = { stepped_axis = "sa1", to = -15 } }] },
  { steps = [{ set_axis = { stepped_axis = "sa1", to = 0 } }] },
]

[[stack.action]]
set_axis = { stepped_axis = "sa1", to = 0 }
press = "long"
```

The place is the knob's own, whatever it moves. If the click is the knob's **Reset**, take it off there first (the green button's menu, **Edit…**): a button can't do both.

### Both pedals on one brake axis

*I sent both toe brakes to the same vJoy axis and only the right one brakes.*

When several axes drive one vJoy axis, the last one in the profile always wins: they don't add up (the app
shows a yellow warning on the one that never counts, with "Merge them"). To have either pedal brake, **merge**
them with `how = "max"`: the merged axis follows the pedal pushed furthest.

```toml
[[merge]]
id = "mg1"
name = "Brakes"
from = [
  { device = "0b1c2d3e-0000-4000-8000-000000000003", axis = "x" },
  { device = "0b1c2d3e-0000-4000-8000-000000000003", axis = "y" },
]
how = "max"
range = "one-sided"

[[stack]]
from = { merge = "mg1" }

[[stack.action]]
to = { vjoy = 3, axis = "rz" }
range = "one-sided"
```

### Full brakes on a button

*I have no toe brakes: one button should brake with both, as hard as it goes, in Microsoft Flight Simulator.*

The sim has one brake per side, so put **two actions** on the button: **+ Add** › **MSFS** › **Brakes** ›
`AXIS_LEFT_BRAKE_SET`, then the same with `AXIS_RIGHT_BRAKE_SET`. Both start on **Hold at** 100 %: held while you
press, let go when you do.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 4 }

[[stack.action]]
to = { game = "msfs", name = "AXIS_LEFT_BRAKE_SET", hold = 100 }

[[stack.action]]
to = { game = "msfs", name = "AXIS_RIGHT_BRAKE_SET", hold = 100 }
```

Softer brakes: a smaller number in both. It's how far the pedal goes, not how hard the plane brakes: 60 % brakes much
less than you'd think. If you have pedals on the same brakes, they take back when you let the button go.

### Tune a radio with an encoder

*I want to tune COM1 with an encoder on my throttle, in Microsoft Flight Simulator.*

The sim has a command for each click of a radio's knob, so nothing to set: one direction of the encoder goes up, the other goes down.
On the encoder's first button: **+ Add** › **MSFS** › `COM_RADIO_WHOLE_INC`, on the other `COM_RADIO_WHOLE_DEC`. Not in the menu yet?
**Manage catalogue…** › **Add a control…** finds them.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 20 }

[[stack.action]]
to = { game = "msfs", name = "COM_RADIO_WHOLE_INC" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }

[[stack.action]]
to = { game = "msfs", name = "COM_RADIO_WHOLE_DEC" }
```

That's the MHz. The decimals are `COM_RADIO_FRACT_INC` and `COM_RADIO_FRACT_DEC`, on a second encoder or on the same one in another mode.
They tune the **standby** frequency: `COM_STBY_RADIO_SWAP` on a button puts it in use. For NAV1: `NAV1_RADIO_WHOLE_INC` and the others. (The A320neo ignores
the NAV ones: the plane puts its own frequency back.)

The transponder has a command per digit: `XPNDR_1000_INC`, `XPNDR_100_INC`, `XPNDR_10_INC` and `XPNDR_1_INC`, each with its `_DEC`.

**Always the same frequency on a button?** In **Add a control…**, take `COM_STBY_RADIO_SET_HZ`, "A button". On the button, **Set to** the
frequency in Hz: 121500000 for 121.500 MHz.

### A button that only works with a lever pulled

*Button 3 should only work with the brake lever pulled past 60 %.*

The first idea is often to make the lever press something (a button or a mode, from a zone) and give button 3 a
condition on that. Don't: **the condition reads the zone itself**. There is nothing in between to set up or break.
It follows the zone when you move its edges. It fails safe when the lever's device goes away (below).

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "slider0" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }
range = "one-sided"

[[stack.action]]
zone = { id = "z4", name = "Pulled", in = [60, 100] }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 3 }
when = [{ zone = "z4" }]

[[stack.action]]
to = { vjoy = 1, button = 3 }
```

The lever gets a zone, "Pulled", from 60 to 100 % and button 3's condition reads it: a part of an axis is always
a zone, so you see it on the lever too. The zone does nothing by itself; it's kept because a condition reads it. The range is in % of the
axis's travel, from its low stop (0 %) to its high stop (100 %): this lever rests at the low stop, so 0 % is at
rest and 100 % fully pulled. The app shows it the way the axis reads (a stick or a rudder: -100 … 0 … 100), and
changing how the axis reads never moves it. It lets go only a little beyond the range, so it doesn't flicker on
the edge. If the lever's device goes away for good, the zone reads off, so button 3 stops working (see "A safety
switch that fails safe").

**In the app, the zone is made from the button's own editor**, no trip to the lever first:
1. Open button 3's action and click **Conditions**.
2. Pull the lever to where button 3 should start working (60 %) and keep it there.
3. Hold **Ctrl** and move the lever a little: the editor asks **"Add a zone here?"** (or offers **"+ New zone here"**
   when the lever has zones already). Click it.
4. The zone is made at once, from where the lever is to its nearest end ("Slider 1 60-100 %") and the condition
   reads it. **Edit zone** on its row opens it on the lever, to rename it ("Pulled") or move its edges; closing it
   brings you back to the conditions.
5. **Done**. Cancel instead and the new zone goes away with it, unless something else reads it.

### A master arm switch: the trigger does nothing while it's off

*The trigger fires, flashes an LED and drops a countermeasure, but only while the throttle's master arm switch is
on. Later I'll add more to the trigger.*

Put the condition **on the whole stack** (`when` under `[[stack]]`), not on each action: every action of the
trigger obeys it, the ones you add later too. With the same condition copied on each action, the day you add one
and forget it there, the trigger fires with the master arm off.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", button = 12 }]   # master arm on

[[stack.action]]
to = { vjoy = 1, button = 1 }   # fire

[[stack.action]]
leds = [{ targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:5" }], color = "red" }]

[[stack.action]]
to = { key = "C" }              # countermeasure
```

A condition on the whole stack wins over the actions' own: while it's false, nothing in the stack runs. The same
on an axis: with the master arm on the throttle's stack, its zones (an afterburner at 80-100 %) are off too while
the switch is off.

### A safety switch that fails safe

*My missiles should only fire when the throttle's safety switch isn't on "safe". What happens if the throttle
goes away mid-flight?*

When a device goes away for good (9 s without it), a condition reading it sees its inputs **at rest**: every
button released, every axis at its rest point. Then "not" applies as usual. So "fire when safe is **not** held"
becomes true and the missiles are allowed with the safety gone. Write the condition on what **allows**, the
"armed" position, never on "not safe":

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }   # the stick's missile button
when = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", button = 14 }] # the safety switch on "armed"

[[stack.action]]
to = { vjoy = 1, button = 2 }
```

With the throttle gone, "armed" reads released: the missiles stay locked. A short dropout (a VPC save, a USB
hiccup, under 9 s) changes nothing: the condition keeps what it read last and the app warns you either way.

Your switch only sends a button on "safe"? Its own software can often give the other position a button of its
own. If not, `not = true` on "safe" is the only way and it allows when the throttle is gone: know that when you
use it.

## LEDs

Everything here is done in the app. First tell it where each LED of a device sits (the first recipe): after that
you pick LEDs by their name on a picture of the device, never by number. The snippets show what the app writes in
the profile file; you don't need to write them yourself.

### Which LED is which (setting up a device's LEDs)

*A Virpil device says it has 54 LEDs (whatever it really has) and their numbers don't follow where they sit.*

Click **Set up LEDs** on the device's card (until it's done, the card says so in yellow). The picture
starts empty, every LED waiting in "Not placed (54)". Click **Find my LEDs**: 7 LEDs light on the device at a time,
each in its own color (red, green, blue, yellow, cyan, magenta, white), with the same 7 squares in the app. Drag
the ones you see lit onto the picture, where they sit on the device, then **Next**, until **Done**. Click a square
to give it a name ("Gear"): the click also blinks that LED on the device for 6 s, to be sure. Ctrl+click or a box
selects several; **Group** gives them a name ("Weapons"), to light them all at once later.

The same place sets **the device's own colors**: what an LED shows when no button and no mode says anything
(click it, pick a color). Places, names, groups and these colors belong to the device: every profile uses them.

- A device with no LEDs at all (a rudder): **This device has no LEDs** at the top. It's no longer offered wherever
  LEDs are set ("It has LEDs after all" takes it back).
- One game needs other groups: in that profile, the gear by **Modes** on the actions page → **LED layer** → **Make this profile's own copy**, then
  change them there. The other profiles keep the device's groups.

Nothing goes in the profile file: it's kept with the device, on this PC.

### An LED that shows a switch or a push button that turns it on and off

*A flip switch should light an LED while it's on; a push button should turn another LED green, then back on the
next press.*

On the button's stack, **+ Add → LED**. The LED editor opens with one step: click its LED to pick one (or a group)
on the picture of the device, click its color to pick another.
- **The flip switch**: under "Press", pick **While held**. The LED follows the switch; off, it shows what's under
  (the mode's color, the device's own, else dark).
- **The push button**: keep **On each press** and tick **Press again**, leaving its list empty. Each press goes from
  the green to what's under and back.

Don't tick "Press again" on a flip switch: a switch only "presses" when you flip it on, so the LED would change
every other flip.

The LED should go back to the mode's color, not dark? That's what an empty "Press again" does: empty means
"what's under shows". A step in it set to "off" is a color like the others (dark): it covers the mode's and the
device's colors, even before the first press.

```toml
# The flip switch: "While held".
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 25 }

[[stack.action]]
leds = [{ targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:3" }], color = "cyan" }]

# The push button: "Press again" ticked, its list empty.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }

[[stack.action]]
toggle = true
leds = [{ targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:2" }], color = "green" }]
```

### A landing-gear light (blink while it moves, then show where it is)

*The gear button: blink red for 4 seconds, then green when it's down; press again: blink red, then off. Even a
quick press should play it all.*

On the gear button's stack, under the vJoy button the game gets, **+ Add → LED**:
- **Press**: the Gear LED, blink red, **Fast**; **+ Step** → a wait of 4 s; **+ Step** → the Gear LED, green.
- Tick **Press again**: the Gear LED, blink red, Fast; a wait of 4 s; the Gear LED, off.

Each press plays its whole list (even a quick one) and its last look stays until the next press. **▶ Show on the
device** plays a list once, to check it without a game. Set the 4 s to how long your ship takes.

When you switch on, the LED shows where "Press again" ends (off) without playing it. The LED shows what you
pressed, not what the game did: if the game missed the press, the light is wrong (the app can't read the game).
A blink's dark half shows what's under (the mode's color, the device's own, else dark).

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack.action]]
toggle = true
leds = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:7" }], color = "red", blink = "fast" },
  { wait_ms = 4000 },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:7" }], color = "green" },
]
leds_off = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:7" }], color = "red", blink = "fast" },
  { wait_ms = 4000 },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:7" }], color = "off" },
]
```

### An LED that blinks, then goes back to the mode's color

*The gear button blinks the gear LEDs and a lone LED beside them red for 4 seconds; then the gear LEDs turn green,
and the lone LED should go back to its usual color, not keep blinking.*

Every step lasts until the end of the wait right under it, then the LED shows what's under (the mode's color, the
device's own, else dark). So put the lone LED in the blink's step and leave it out of the steps after the wait:
- the Gear group and the lone LED, blink red, Fast;
- a wait of 4 s;
- the Gear group, green.

The gear LEDs turn green after the 4 s, the lone LED goes back to its color. What comes after the last wait stays
(as long as the button is held or until the next press for "On each press"). To blink again later, put the blink
step again after a wait. To go back to the mode's color at the end too, add a last wait: "green, wait 6 s" shows
green 6 s, then the mode's color.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
on_press = true
leds = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", group = "g2" }, { device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:9" }], color = "red", blink = "fast" },
  { wait_ms = 4000 },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", group = "g2" }], color = "green" },
]
```

(`g2` is the Gear group, `onboard:9` the lone LED.)

### A whole panel in one color, one of its LEDs in another

*Master Arm on: the weapons LEDs red, but the Fire button's LED white.*

One LED action on the Master Arm switch, **While held**, with two steps and no wait between them: the Weapons group
red, then the Fire LED white. An LED picked on its own beats its group in the same action, even when a later step
turns the group another color. The Fire button's own LED action, when you press it, beats Master Arm's red too.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 25 }

[[stack.action]]
leds = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", group = "g1" }], color = "red" },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:5" }], color = "white" },
]
```

(`g1` is the Weapons group: the file names a group by a short ID, the app shows its name.)

### LEDs on an axis's zones (a gear lever on an axis)

*The lever's top zone sends "gear up" and blinks the LEDs red then cyan; its bottom zone sends "gear down" and
blinks them red then green. Going up worked, but going back down left the LEDs on the "up" colors.*

Give each zone its own LED action (**+ Add → LED** in the zone's stack) and pick **While held**, not "On each
press". "On each press" keeps its LEDs for good once it has played; with two of them on the same LEDs, the one
lower in the profile always wins, so the other never shows again. "While held" plays while the lever is in the
zone and gives the LEDs back when it leaves: only the zone you're in drives them. (A quick pass through a zone cuts
its list short: what's under shows at once.)

The lever already down when you switch on: the LED is green at once, without the red blink. Moving the lever plays
the whole list again.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "rz" }

[[stack.action]]
zone = { id = "z1", name = "Gear up", in = [90, 100] }

[[stack.action]]
zone = { id = "z2", name = "Gear down", in = [0, 10] }

[[stack]]
from = { zone = "z1" }

[[stack.action]]
to = { vjoy = 1, button = 57 }
pulse = "press"

[[stack.action]]
leds = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", led = "slave:7" }], color = "red", blink = "slow" },
  { wait_ms = 4400 },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", led = "slave:7" }], color = "medium cyan" },
]

[[stack]]
from = { zone = "z2" }

[[stack.action]]
to = { vjoy = 1, button = 58 }
pulse = "press"

[[stack.action]]
leds = [
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", led = "slave:7" }], color = "red", blink = "slow" },
  { wait_ms = 4500 },
  { targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000001", led = "slave:7" }], color = "green" },
]
```

### A mode that repaints the panel, without hiding what the buttons show

*In Missile mode the whole throttle should go purple, but the gear LED must keep showing the gear.*

The gear by **Modes** on the actions page → select Missile → **LED layer**: the device's picture as Missile sees it. Click LEDs (or a group's name)
and pick purple; **Clear** lets what's under show again. A color from below shows muted, with where it comes from
("from Default", "from the device's setup").

Nothing else to do: a button that works in a mode keeps its LED there and the mode only paints the LEDs no button
is using. A small blue dot marks those LEDs ("Shown by Button 1 here"). To change the gear LED in Missile on
purpose, give Missile its own stack for the gear button. Leaving Missile brings the colors of the mode under it
back.

```toml
[[mode]]
id = "m1"
name = "Missile"
leds = [
  { device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:1", color = "purple" },
  { device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:2", color = "purple" },
]

# Button 3 turns Missile on and off.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 3 }

[[stack.action]]
switch = { toggle = "m1" }

# The gear button: its LED red while held, in every mode.
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
leds = [{ targets = [{ device = "0b1c2d3e-0000-4000-8000-000000000002", led = "onboard:2" }], color = "red" }]
```

### The same LED setup on several buttons or in another profile

*The gear lights took a while to set up; another ship's profile needs the same.*

In the LED editor, **Save as preset** gives it a name. On any other button, in any profile: **+ Add → LED**, then
**Load preset**. The LEDs of a preset are set in one place: **Edit for all N buttons** changes it for every button
using it, in every profile; **Detach** gives this button its own copy, to change it here only. Deleting a preset
changes nothing on the device: each button keeps its steps as its own copy.

A preset uses the device's LEDs and groups (from Set up LEDs), so it works in every profile. A profile from another
PC whose preset isn't on this PC loads: that button's LEDs stay dark and an orange line says so.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
led_preset = { id = "5c7e9a2b-1f3d-4e6a-b8c0-d2e4f6a8b0c1", name = "Gear" }
```

### What the LEDs do while the inputs are held

*Ctrl+Shift+A holds the axes while I tune and every LED blinks orange meanwhile. Can I change that?*

Yes: press **F3**, or click the cog at the top right and pick the **App signals** tab. It's the LED
editor, shorter: steps, LEDs, colors, blinks and waits, with ▶ Show on the device. **All LEDs** means every placed
LED of every device set up, one set up later too. **Reset to default** gives the app's own back.

A signal is on top of everything. Between two blinks each LED shows its own color, so you still see where the gear is. When it ends, each LED shows what it would show
now: a gear light that finished its blink meanwhile comes back green.

Nothing goes in the profile file: a signal belongs to this PC, for every profile.

### My Loupedeck is too bright at night

*Night falls while I fly and the screen that was fine at noon is harsh.*

Click the **sun** at the top right and drag, or turn the mouse wheel over it: 10 steps, 10 is full and the lowest is never black.
The Loupedeck's screen and round buttons follow, a DualSense's lightbar too. Virpil LEDs don't. No sun? No device on this PC can follow.

To do it in flight, put it on an encoder: on its first button **+ Add** › **Brightness**, **Up**; on the other one **Down**. On a push
button, keep it held and it goes on.

```toml
[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 21 }

[[stack.action]]
brightness = "up"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 22 }

[[stack.action]]
brightness = "down"
```

The level is this PC's, not the profile's: it stays through a change of profile, Off and a restart. A dim color stays dimmer than a full one at every level.

### My trim on a Loupedeck's key, with its value

*I want to see how much trim I have, as in a plane. Better: the key switches it on and off.*

[Trim the stick with a knob](#a-trim-on-a-knob-or-two-buttons) first. In the trim's window, under **Screen**, click the red dot beside "Show on" and
**Ctrl + press** the key. It says what the stick really gets, "Trim +12 %". A saturation's window has the same.

For the key to switch it, make a mode for it, "Trim" say, then:

- on the key, in Default: **+ Add** › **Mode switch** (toggle, to Trim) and **+ Add** › **Screen** with the text "Trim off";
- on the stick, in Trim: a copy of its stack, with the trim there only and its **Screen** on the key. Its blue light: **Name and lights…**, then **+** in
  the **Background** list.

```toml
[[mode]]
id = "m1"
name = "Trim"

[[stepped_axis]]
id = "sa2"
name = "Pitch trim"
up = { device = "0b1c2d3e-0000-4000-8000-000000000003", button = 28 }
down = { device = "0b1c2d3e-0000-4000-8000-000000000003", button = 27 }
clicks = 100

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000003", button = 12 }

[[stack.action]]
screen = { on = { device = "0b1c2d3e-0000-4000-8000-000000000003", button = 12 }, text = "Trim\noff" }

[[stack.action]]
switch = { toggle = "m1" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000002", axis = "y" }
mode = "m1"

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack.action]]
trim = { vjoy = 1, axis = "y" }
max = 30
by = { stepped_axis = "sa2" }
screen = { on = { device = "0b1c2d3e-0000-4000-8000-000000000003", button = 12 }, name = "Trim", leds = [{ targets = [{ this_key = true }], color = "medium blue" }] }
```

Switched off, the stick is back to its curve, eased. The knob stays where it was: switched on again, the trim is back. While SideStick is off every key
shows its number.

## Devices

### Changing the device setup (VPC software) while the app runs

Nothing to do: the device disappears for a moment and comes back: the app picks it up again. While it's
away, what it drives is released, but the app remembers where everything was: toggles stay on, modes stay as
they were. When it's back, switches that didn't move meanwhile do nothing (no click, no mode change); a switch
that did move follows, without a click.

### Updating my Virpil devices' firmware

*A new VPC firmware: what to do so nothing is lost (from a real update, 2026-11-27).*

1. **Before**: export each device's VPC profile in VPC's software. The update starts every device on a new default
   profile, and the old files may not even load on the new firmware: keep them to read your settings back by hand.
2. **Quit SideStick** (tray, Quit) while you flash, then flash each device as Virpil says.
3. **In VPC's software, after the update**:
   - **recalibrate every device** in VPC first (its own calibration). After our flash, a mini-stick jumped to its end
     for 2 ms now and then, a burst of them; after a recalibration there were none (we don't know for sure why);
   - set **deadzones to off**, curves to linear and smoothing off, as before;
   - set **"Dynamical Deadband" to 0.00 on every axis**: the new profiles put 0.50 on every mini-stick (one axis had
     2.00), a hidden deadzone that makes small moves come out in jumps;
   - don't remake a lever position as a button of its own there: a SideStick zone does that and survives the next
     update;
   - in VPC's **LED** tab, **clear any LED tied to a button** (we had left one on the throttle): the device
     then repaints its LEDs by itself when you press that button, over SideStick's colors (your device's colors look
     lost at a mode switch).
4. **Launch SideStick**: if a device lost buttons, home says so ("It will work, but only partly") with each input
   that reads nothing now, and each stack shows "doesn't exist on the device any more" with **Remove**. Your game
   only sees vJoy: none of its bindings need redoing.
   **Press a few buttons you know** on each device (the actions page lights them): if the new VPC profile numbers them
   differently, SideStick can't tell by itself.
5. **Recalibrate each device in SideStick** (···, Setup): VPC's new calibration changed what they send.

### A device unplugged for good (or a cable that came loose)

After 9 seconds offline, the app counts it as gone: its toggles turn off and the modes its buttons held end,
with a red flag in the `run` window. If it was the only device that could switch out of the current mode, the
mode stays as it is and a second red flag says so. Plug it back in: it starts like at launch, a switch that is
on counts as on.

### Removing a device I no longer use

*I took a panel off my rig for good and don't want it listed any more.*

Unplug it, then choose **Remove this device…** in its card's cog (while Off). The dialog lists exactly what goes: its
stacks in each profile, its parked stacks, its calibration, name and color, its saved captures and checkup history. It
also lists what stays reading it (a condition or an LED of another device): those show as a missing device in the
profile, for you to fix. Delete keeps a safety copy of everything first, in `%APPDATA%\SideStick\deleted`, and a
green toast links to it.

While it's still plugged in, Delete stays grayed: plugged in, it would come back at once as a new device. To keep a
plugged device but have the app leave it alone, tick **Ignore this device** instead.

### Star Citizen mixed up my joysticks

*After a Windows update or a replug, Star Citizen sees the left stick where the right one was: every binding
lands on the wrong stick.*

Star Citizen numbers the vJoy devices, not your sticks. So swap which vJoy device each stick feeds, and the
game sees them back where they were:

- Switch off, then click **Pre-map** on home (it's always there while Off, even with nothing new to map, once the profile has a device).
- Put the two sticks on each other's vJoy device, then **Do it**.
- Everything a stick does goes with it: its curves, zones, modes and macros stay as they are, and its axes and
  buttons keep their numbers. Only the vJoy device they land on changes.
- Devices sharing a vJoy device move together (a rudder sharing the left stick's goes with it).
- Ctrl+Z undoes the whole swap.

No need to rebind anything in the game.
