# Zones { #zones }

A zone turns a part of an axis into a button. Move the axis into the zone: the button is pressed. Move it out: the
button is released.

![A lever outside its zone, then in it](img/zones-idea.svg)

The axis keeps working as before: a throttle can drive your engines and press a button at the end of its travel. A
zone can do almost anything a button does: press a vJoy button or a key, switch modes, light an LED, run a macro.

An axis can have several zones. A lever with one at each end works like a switch with two positions:

![Two zones on one lever, one at each end](img/zones-two.svg)

## Adding one

On the actions page, open an axis, then **"+ Add"**, **"Zone"** and what it should do first.

![+ Add, Zone, then the zone in the axis's stack](img/zones-add.svg)

The new zone sits at the far end of the axis, with a number for a name. **"+ Add to zone"** gives it more actions.
They work as on a button: "held" lasts as long as the axis is in the zone, a click happens once, as it enters.

## Its edges

The bar is the whole travel of the axis, the blue part is the zone. It lights up while you're in it.

![The zone's bar: what to drag, what to double-click](img/zones-edges.svg)

- **Drag** an end to resize the zone, its middle to move it. The change applies when you let go.
- **Double-click** a value to type it.
- **Click** an end, then the **arrow keys** move it by 1 %.
- **By feel**: hold the axis where the zone should start and use **"Edge here"**. See
  [Hold inputs](first-profile.md#hold-inputs).

Two things worth knowing:

- **A zone reads your lever, not what the game gets.** A curve or a deadzone on the same axis doesn't move it.
- **It lets go a little late**, 1 % past its edge, so an axis resting right on the edge doesn't press again and again.

## Its name and the rest

**Double-click** the zone's title to rename it: "Afterburner" says more than "1". The same panel has "Edge here" and
its conditions. A **right-click** on the title disables or deletes it.

"Triggers a condition" on a zone means that a [condition](conditions.md) reads it. Such a zone can have no action at all and still be
useful. Without an action or a condition, a zone does nothing, so SideStick removes it and tells you.

A zone belongs to its axis's stack, so it follows the [modes](modes.md) like the rest: a mode inherits it or gets its
own copy with "Copy stack". The same zone can then start at 90 % in one mode and at 80 % in another.
