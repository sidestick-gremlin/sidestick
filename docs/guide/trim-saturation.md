# Trim and saturation { #trim-saturation }

Two ways to adjust an axis **while you fly**, with a knob or any spare axis:

- **A trim moves where it rests.** The nose drops when you let go of the stick? A little trim holds it up for you.
- **Saturation makes it stronger or softer.** Think of the **volume knob** on a radio: up is louder, down is quieter and
  silence stays silence. Your stick at rest stays at rest.

![A trim moves the whole line, saturation turns it around its middle](img/trim-saturation-idea.svg)

You need something to move them: **any axis you don't use** will do, a wheel, a slider or a small lever. None left? Make
[an axis from buttons](buttons-axis.md). It's "the knob" below.

## Trim { #trim }

On the line of the axis's output, the **"+"**, then **"Trim"**:

- **Moved by**: hold Ctrl and move the knob.
- **Maximum**: how far it goes. With ± 30 %, the knob all the way up adds 30 %, all the way down it takes 30 % away.
- **Inverted**: for a knob that turns the wrong way.

The knob in its middle changes nothing. Turn it: the whole line moves on the graph and the stick's rest with it. Your curve and its
deadzone stay under your hand.

**One knob trims one axis**: pitch and roll need a knob each.

**A slider with no click in its middle** is hard to put back exactly there, so the stick you let go is a little off. Give it a
rest zone in the middle, in its [calibration](devices.md#tweaking-the-results).

**On a Loupedeck**, a key can [show how much trim there is](#screen).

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

## See it on a key { #screen }

With a [Loupedeck](loupedeck.md) in your profile, both windows have a **"Screen"** part, under the settings:

1. **"Show on"**: click its red dot, then hold **Ctrl** and press the key you want.
2. Turn the knob: the key says what your axis really gets, "+12 %" or "−12 %".

It's called "Trim", "Saturation" or like your preset. **"Name and lights…"** changes that, [lights the key](loupedeck.md#light)
or gives it [another look](loupedeck.md#look): a dial turned to the left is a real trim indicator.

**Several axes on one preset** share one key: pick it on one of them, it's there for all.

**0 %** means that nothing is added right now: the knob is in its middle or a [condition](conditions.md) holds it back.

To take it off, click the bin beside the key's name.

## Good to know

- **[Zones](zones.md) don't follow the saturation**: a zone at 90 % of your throttle stays at 90 % of the lever.
- **An output limit still holds**: with a limit of 80 %, neither goes over it.
- **Both on one axis?** Yes. The saturation never makes the trim smaller.
- **The knob's device unplugged?** Its trim or its saturation goes away and your axis is back to its curve alone.
