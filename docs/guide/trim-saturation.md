# Trim and saturation { #trim-saturation }

Two ways to adjust an axis **while you fly**, with a knob or any spare axis:

- **A trim moves where it rests.** The nose drops when you let go of the stick? A little trim holds it up for you.
- **Saturation makes it stronger or softer.** Think of the **volume knob** on a radio: up is louder, down is quieter and
  silence stays silence. Your stick at rest stays at rest.

![A trim moves the whole line, saturation turns it around its middle](img/trim-saturation-idea.svg)

You need something to move them: **any axis you don't use** will do, a wheel, a slider or a small lever. None left? Make
[an axis from buttons](buttons-axis.md). It's "the knob" below.

## Trim { #trim }

A trim is a [merge](merge-split.md#merge): your stick and the knob, added.

1. On the stick's axis, the **"···"**, then **"Merge with another axis…"**.
2. **Hold Ctrl and move** the knob: it fills the second line.
3. Pick **"Both added"**, then "Done".

The knob in its middle changes nothing. Turn it and the stick's rest moves with it.

## Saturation { #saturation }

On the line of the axis's output, the **"+"**, then **"Saturation"**:

![The "+" on the output's line, then the saturation's window](img/saturation-window.svg)

- **Moved by**: hold Ctrl and move the knob.
- **Maximum**: how far it goes. With ± 30 %:
    - **all the way up**, you get everything at 70 % of the stroke. Quick, for a dogfight.
    - **all the way down**, the full stroke gives 70 %. Gentle, for a landing.
    - **in the middle**, your curve alone.

Turn the knob: the graph bends as you do.

**The same knob for several axes**: "Save as preset", then load that preset in the saturation of each other axis. The knob
comes with it.

**Saturation or a precision curve?** A [condition](conditions.md) switches to another curve at once, by pressing something.
With saturation you choose how much. Take the one that suits you or both.

## Good to know

- **[Zones](zones.md) don't follow the saturation**: a zone at 90 % of your throttle stays at 90 % of the lever.
- **An output limit still holds**: with a limit of 80 %, saturation never goes over it.
- **The knob's device unplugged?** The saturation goes away and your axis is back to its curve alone.
