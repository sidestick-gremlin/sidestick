# Conditions { #conditions }

A condition makes something work only while something else is true. A trigger that fires only while the master arm
switch is on. A softer curve only while a button is held. When the condition is false, what it's on does nothing.

![A trigger with a condition: false, then true](img/conditions-idea.svg)

A condition can read:

- **a button**: held or not held
- **a hat**: pushed one way
- **a [zone](zones.md)**: the axis is in it or not
- **your game**, with an [add-on](addons.md): the landing gear is down, for example

## A mode or a condition? { #mode-or-condition }

Both make an input do something else, so which one? Our rule of thumb:

- **A [mode](modes.md) for a context**: you're landing or in combat, so many inputs change together.
- **A condition for a combination**: this one thing depends on that other one.

It's a guideline, not carved in stone. Many setups work both ways and every pilot thinks differently: pick the one
that makes sense to you.

**A condition can't read a mode, but it can read what switches it.** Say a lever's zone holds your Landing mode: give
your condition the same zone and it's true whenever that switch is on. This works with a mode switched "while held".
A "toggle" or "for good" button is usually let go right after the press while the mode stays on: the condition would
only be true during the press.

## Where they apply

Conditions go in three places, with the same window for all three:

![The three places: the whole input, an action, a zone](img/conditions-where.svg)

1. **The whole input**: the "···" at the right of its name, then "Conditions…". While it's false, nothing on this
   input runs.
2. **One action**: a right-click on its line or the "Conditions" button in its editor.
3. **A zone**: a right-click on its title.

With conditions in several places, they all have to be true: the input's, the zone's and the action's.

The **funnel** at the right of a line says there's a condition: green while it's true, gray while it's false. A click
on it opens the window.

### Why: the precision curve

You like your stick's curve to fly but you want a softer one to aim or to land. Give the axis both: the normal curve
first, then the soft one under it with a condition (the **+** on the axis's output adds a curve).

![Two curves on one axis, the lower one with a condition three inputs can turn on](img/conditions-precision.svg)

When several curves drive one axis, the lowest one whose condition is true wins. So the soft curve takes over while its
condition is true and the normal one comes back after. The change is eased: the axis doesn't jump.

Several inputs can turn it on. Here, any of the three is enough: a lever pushed into a zone, the gear lever down or a
button.

### A condition that goes with a preset

A precision curve rarely stays on one axis. Save it as a **preset** ("Save as preset" in the curve editor) and you set
its condition only once in your profile:

- **Add the preset** on another axis, under its normal curve: it comes with its condition.
- **Change the condition** from any of these axes: it changes for all of them. The curve editor says so: "same on 6
  axes".
- **One axis needs something else?** Right-click its curve, "Use its own condition".

## The window

![The Conditions window](img/conditions-window.svg)

### Point at it: hold Ctrl { #ctrl }

The quickest way to add a condition is to **show SideStick the input**. With the window open, hold **Ctrl** and:

- **press a button** or push a hat: it's in the list.
- **move an axis**: SideStick offers its zones. Pick one.

**No zone there yet?** Leave the axis where the zone should start and click **"Add a zone here?"**. SideStick makes
the zone from there to the nearest end of the axis. "Edit zone" on its row lets you adjust it, then brings you back.

![Ctrl and a button, then Ctrl and an axis](img/conditions-ctrl.svg)

**"+ Condition"** lists the inputs your profile uses, by device, for when one is out of reach. What a game says is
there too. It's not as nice but it's there if you want to.

### Reading a row

- **held** or **on**: what makes it true. **"Invert"** turns it round: true while the button is *not* held.
- **true** or **false**: what it is right now. Press your button and watch it change.

### All or any

With two rows or more, choose at the top:

- **all**: every row must be true.
- **any**: one is enough.

### Now

The line at the bottom of the window is the result of all the rows: **true** or **false**, right now.

![The bottom of the window: "Now", then "+ Light"](img/conditions-now.svg)

**"+ Light"** beside it shows that result on your device: an LED lit while it's true. [See it on your LEDs](#light)
tells you more.

"Done" keeps your changes, "Cancel" forgets them.

## See it on your LEDs { #light }

With a condition, the same button doesn't always do the same thing. An LED can tell you, without a look at the screen:
**"+ Light"** at the bottom of the window, then pick the LEDs and their color.

![A condition false, then true with its LED lit](img/conditions-light.svg)

The LED is lit while the condition is true and what it's on is running, over the [mode's colors](leds.md#led-order).
Then it goes back to what it was showing. For the precision curve, a green LED says "soft" at a glance wherever
you lit it, whichever input turned it on.

Your device's LEDs have to be [set up](leds.md#leds-set-up) first.

## Good to know

- **This is an advanced tool**: you can fly for a long time without it.
- **Nothing stays stuck**: if a condition turns false while you hold a button, letting go still releases what you
  pressed.
- **A zone read by a condition** says so in green: "Triggers a condition". It doesn't need an action of its own.
