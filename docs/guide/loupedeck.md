# The Loupedeck { #loupedeck }

**Your Loupedeck becomes a joystick with screens.** Its keys, knobs and buttons go to your game like any device's.
Its screens show what you want: a word on a key, a value beside a knob, a color when your landing gear is down.

![The Loupedeck Live and the number of each of its inputs](img/loupedeck-map.svg)

*For now, it works with the Loupedeck Live only.*

## Plug it in { #plug }

1. **Quit Loupedeck's own software** (Logitech's) from its icon near the clock: right-click it, then quit. Closing its window
   isn't enough, it goes on in the background. Only one app can use the device at a time.
2. Plug it in: it shows on home like your other devices and each key lights up with its number.
3. Add it to your profile, then **"Pre-map"**, as in [your first profile](first-profile.md).

There's nothing to calibrate and nothing to hide: games never see the Loupedeck itself, only what SideStick sends them.

Its card says **"taken by Logitech's app"** or **"taken by another app"**? That software still runs. Quit it and SideStick
takes the device by itself, within a second or two. SideStick never closes it for you.

**It's back after each restart?** Logitech's software starts with Windows. To stop that: Windows' Settings › **Apps** ›
**Startup**, then switch **LogiPluginService** off. Leave it on if you use it for another of Logitech's devices: quit it before you
play instead.

## What's on it { #inputs }

- **The 12 keys**: buttons 9 to 20, the number each one shows. A key is pressed as long as your finger is on it.
- **The 8 round buttons**: buttons 1 to 7 as printed on them. The one marked 0 is button 8.
- **The 6 knobs**: three buttons each, one when you press it, one per click to the left and one per click to the right. A
  knob can also be [an axis](buttons-axis.md).
- **The 2 strips**: two axes. Slide your finger along one, the bar follows.

No need to learn the numbers: hold **Ctrl** and press, SideStick goes to the right line.

## Write on a key { #key }

On the key's line, **"+ Add"**, then **"Screen"**:

![The Screen window: the key, its text, its colors](img/loupedeck-window.svg)

1. **"Show on"** is that key already.
2. **Type your text**, up to three lines. It's written as big as it fits.
3. **Pick the colors** if you want: the text's and the background's. **"slow"** and **"fast"** make them blink.

"Done", then switch on: the key shows it. **While SideStick is off, the keys show their numbers**, so you can find them while
you set up your profile.

## Read data from somewhere else { #read }

A key can also show what happens somewhere else: an axis of your throttle, the landing gear in your game. One idea to
remember:

**The "Screen" action goes where the data comes from. "Show on" says where you see it.**

So you don't start from the key: you start from what you want to read.

### Your trim, from your throttle { #trim }

You have a trim on a small axis of your throttle and you want to see it on key 12. The data comes from the throttle, so
the "Screen" action goes on the throttle's axis:

![The Screen on the throttle's axis, "Show on" key 12, then the trim on key 12](img/loupedeck-trim.svg)

1. Open your **throttle**. On the trim's axis, **"+ Add"**, then **"Screen"**.
2. **"Show on"** is waiting for you: hold **Ctrl** and press key 12.
3. **"Name above it"**: "Trim". "Done".

Switch on and move the axis: the number follows on the key. There's nothing to do on the Loupedeck's own page.

**"What the game gets"** is the value after your curve. **"Where it is"** is the position of the axis itself.

**A knob that [trims](trim-saturation.md#trim) your stick?** Put the "Screen" action on that knob, not on the stick. The key says the trim,
"Trim 12 %", as in a plane.

### The landing gear, from your game { #game }

Same idea with an [add-on](addons.md) for your game. The add-on has a page too, with what the game says. The data comes from
the game, so the "Screen" action goes there:

![The Screen on the line "Gear handle is down", then key 9 with the landing gear up and down](img/loupedeck-gear.svg)

1. On key 9, a "Screen" action with the text "Gear", as [above](#key). It's what you see the rest of the time.
2. Open the **add-on**. On the line that says the landing gear is down, **"+ Add"**, then **"Screen"**.
3. **"Show on"**: hold **Ctrl** and press key 9.
4. Text "Gear down", green background. **"While it's on"** is picked already: it shows only while the landing gear is down.

**A key shows one thing at a time.** Its own text is the base. What comes from somewhere else goes over it and when that
stops, the base is back.

## Show a knob's value beside it { #strip }

Each strip is also three small screens, one beside each knob. Same idea again: the data comes from the knob, so the "Screen"
action goes on the knob's axis.

First, make the knob [an axis](buttons-axis.md), "Zoom" for example. Then:

1. On that axis, **"+ Add"**, then **"Screen"**.
2. **"Show on"**: hold **Ctrl** and touch the strip, right beside the knob.
3. **"Name above it"**: "Zoom".

![The strip shows its bar, then the zoom while you turn the knob, then its bar again](img/loupedeck-strip.svg)

On a strip, the value shows when it changes, then the bar comes back after 1.5 seconds. **"Stays after a change"** makes it
longer or shorter. On a key, it stays there all the time.

## Good to know

- **Feel your presses**: **"Buzz on each key"**, in the menu of the Loupedeck's cog on home. A short hum at each press, while
  SideStick is on.
- **The keys and the round buttons are LEDs**, already placed: a color of their own, a [mode's colors](modes.md#leds) or an
  [LED action](led-actions.md). With nothing set, they're dark. On a key, the whole square lights up
  behind the words, unless its "Screen" action has a background.
- **Too bright at night?** Turn the [brightness](brightness.md) down: the sun at the top right of SideStick.
- **Your finger on a strip** brings its bar back right away.
- **A value that never stops moving**, like an airspeed, hides the strip's bar for good. Put it on a key.
- **Another text in another [mode](modes.md)**: give the key its own "Screen" action in that mode.
- **An axis in a [merge](merge-split.md#merge)**: put the "Screen" action on the merge. It shows the two together, not one of them
  alone.
- **"—" on a screen**: the device or the game that gives the value isn't there.
- **You want to use Loupedeck's own software for a while?** Close SideStick first: it keeps the device as long as it runs.
