# An axis from buttons { #buttons-axis }

Out of levers? **SideStick makes an axis out of two buttons.** Two push buttons or an encoder, the knob that clicks as it
turns: your game sees a real axis.

![Two push buttons or an encoder, SideStick, then an axis](img/buttons-axis-hero.svg)

A zoom, a brightness, a [trim](trim-saturation.md#trim): anything the game wants on an axis. It takes a curve or
[zones](zones.md) like any other.

It works with the encoders and buttons of all your devices.

## How to make one { #make }

Find the button that should go **up**: press it or turn the encoder that way and its line lights up. On that line, the **"···"**,
then **"Make it an axis with another button…"**:

![The button's "···", then the window of the new axis](img/buttons-axis-window.svg)

1. **Name** it after what it moves: "Zoom".
2. **Up** is there already: it's the button you started from.
3. **Down** is waiting for you: hold **Ctrl** and press the other button or turn the encoder the other way.
4. **Reset**, if you want one, puts it back in the middle. Click its red record button, then hold Ctrl and press a third
   button. Pressing the encoder itself is a good one.

The two in the wrong order? The **⇅** beside them swaps them.

After "Done", the axis is there but it doesn't do anything yet. **"+ Add"** gives it an output, as for any axis.

## How it works: steps { #step }

A lever has a position: it stays where you put it. A button doesn't: it's pressed or it isn't. So SideStick keeps the
position for you. Each press moves it **one step** and between two presses it stays where it is:

![Three presses up, nothing, then two presses down: the axis moves step by step and stays](img/buttons-axis-idea.svg)

An encoder is the same: each click is a press, on one button when you turn right and on the other when you turn left.

**How big is a step?** That's **"Step"** in the window. Fine: small steps, many clicks from one end to the other. Coarse: the
opposite.

![The same three clicks, with a fine step and with a coarse one](img/buttons-axis-step.svg)

Don't count, feel it: press or turn and watch **"Try it"** move, then slide "Step" until you like it. Hold a button down
and it keeps going.

## Put it at a place, on a press { #set }

A zoom you always set the same way? **One button puts the axis where you want it.** On that button, **"+ Add"**, then
**"Set an axis to…"**:

1. **Axis**: hold Ctrl and turn the encoder or press one of its two buttons.
2. **Set to**: the place, from -100 to 100 %. 0 is the middle.
3. **Which presses**: every press, a short one or a long one.

The encoder goes on from there. **Several places on one button?** That's a [cycle](cycles.md): **"Add row ›"**, then **"Axis"**,
one row per place. Add a "long press" that sets it to 0 and a hold puts it back in the middle.

If the button is the axis's **Reset**, take it off there first: a button can't do both.

Only an axis made from buttons can be set: a lever is where your hand puts it.

## What becomes of the buttons

As with a [merge](merge-split.md#merge), nothing is lost:

- Their lines have a green **"⇅ Zoom"** button and show what the axis does.
- What each button did before is kept aside. **"Off in this mode"** in the green button's menu gives you the buttons back in
  one [mode](modes.md), "Delete…" everywhere.

## Good to know

- **It starts in the middle** each time you switch SideStick on. It stops at both ends.
- **Your encoder misses clicks when you turn it fast?** Many devices send each click as a short press and can't start the next
  one before it ends. On a Virpil, that's the [encoder delay](virpil.md#virpil-encoders).
- **A switch that stays on** is a button held down: the axis goes all the way to its end. Take a push button or an encoder.
- **It keeps its place** when you change mode, even in a mode where it's off.
- **Device unplugged?** It goes back to the middle. A cable loose for a moment doesn't move it.
