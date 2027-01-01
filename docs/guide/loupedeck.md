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

![The Screen window: the key, its text, what lights it](img/loupedeck-window.svg)

1. **"Show on"** is that key already.
2. **Type your text** under the picture, up to three lines. It's written as big as it fits.
3. **"Press again"**, if you want, adds a second text: "Lights off", then "Lights on". Each press shows the other one.

You'd rather have a picture? Click **"Icon"** under "Look", then pick one of the 48: type "gear" or "fuel" to find it. Your text becomes its name. You have your own? [Use your own picture](#picture).

"Done", then switch on: the key shows it. **While SideStick is off, the keys show their numbers**, so you can find them while
you set up your profile.

## Light it up { #light }

Each key is an LED too. You can light three parts of it, each on its own:

![The same key three times: its background blue, its number yellow, a red frame around it](img/loupedeck-parts.svg)

The window has a list for each one. **"+"** lights that part and asks from what:

- **The key itself** is first in the list. With one text it's always lit. With two, it lights up with the second one.
- **Something else**: hold **Ctrl** and press any button or pick a [zone](zones.md) or what your [game](addons.md) says. A red ring on
  the overspeed warning, for example.

It starts green, in the window of [LED actions](led-actions.md): pick your color there, a blink or several steps. A button's light
stays on after the press, unless you pick ["While held"](led-actions.md#when) there.

Back in the list, point at a line: the picture shows the key with that light. A click changes it, the **"✕"** at its end takes it off.

"Data" is there only when the key shows an icon or a number: [that's next](#read).

### A color you didn't ask for? { #under }

![An orange key: the gray line under Background says "Mode Combat"](img/loupedeck-under.svg)

The gray line under "Background" says where it comes from:

- **"Mode Combat"**: the color that this [mode](modes.md#leds) gives the key.
- **"The device's own color"**: the one you gave it when you [set up its LEDs](leds.md#leds-set-up).

It shows as long as nothing else lights the background. You want this key dark? Light its background yourself, in black.

**The words turn black or white by themselves**, whichever reads best on the color behind them.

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
3. Type its name under the picture: "Trim". "Done".

Switch on and move the axis: the number follows on the key. There's nothing to do on the Loupedeck's own page.

**"What the game gets"** is the value after your curve. **"Where it is"** is the position of the axis itself.

**SideStick trims your stick for you**, with a knob? No "Screen" action to add: [the trim's own window](trim-saturation.md#screen) picks the key. It says
"Trim +12 %", as in a plane.

### The landing gear, from your game { #game }

Same idea with an [add-on](addons.md) for your game. The add-on has a page too, with what the game says. The data comes from
the game, so the "Screen" action goes there:

![The Screen on the line "Gear handle is Down", then key 9 with the gear handle up and down](img/loupedeck-gear.svg)

1. Open the **add-on**. On the line "Gear handle is Down", **"+ Add"**, then **"Screen"**.
2. **"Show on"**: hold **Ctrl** and press key 9.
3. Type "Gear up" under the picture. It's what you see the rest of the time.
4. Tick **"While it's on"** and type "Gear down" under the second picture.
5. **"+"** beside "Background", then the first line of the list: the key turns green with "Gear down". "Done" twice.

The key follows the game, not your presses: it's right even when you move the gear with your mouse.

**One "Screen" per key** in each [mode](modes.md). A key that already has one can't be picked: an orange line says what it shows, with a link to go
there. Everything else can still [light it](#light).

## Pick its look { #look }

The same value can look very different. **"Look"**, in the "Screen" window, is a row of small live pictures of your key. Click the one you
like:

![A key in its seven looks: number, ring, dial, bar, graph, text, icon](img/loupedeck-looks.svg)

- **Number**: the easiest to read.
- **Ring** and **Dial**: where it is between its two ends, at a glance. The arrows turn the dial: **→** for flaps, its low end at the top, **←**
  for a pitch trim, its low end at the bottom.
- **Bar**: the number and a bar under it.
- **Graph**: its last 30 seconds. Am I climbing?
- **Text** and **Icon**: no value, your words only.

Your name, your colors and your settings follow from a look to another, so try them all.

**A game's number has no end**: SideStick can't know how fast your plane flies. So the scale grows by itself: 0 to 100, then 200, 500, 1000… You know
it? Type it in **"From"** and **"To"**, 0 and 320 for example.

**Your [zones](zones.md) show too**, as a small mark on a ring, a dial or a bar: the top speed of your flaps, for example. On an axis, pick
"Where it is" to see them.

**A long number gets small** in a ring or a dial. For an altitude, take a bar or a graph.

On a ring, a dial or an icon, the light called "Ring" is its own circle. On the others it's a frame around the key.

## Use your own picture { #picture }

You have an icon pack or a picture you like? Put it on a key:

1. Under "Look", click **"Icon"**, then the button with the icon's name.
2. **"A picture of yours…"**: pick a PNG or a JPG, 5 MB and 16 million pixels at most.

SideStick keeps its own small copy, so you can move or delete your file. Your pictures stay at the top of that list for your other keys.

- **No name? It fills the key.** With a name, it's a bit smaller, under it.
- **Its black lights up.** The color of the key takes the place of the black in your picture. No black in it, like a photo? Light the
  [ring](#light) instead: you get a frame around it.
- **Two pictures on one key**: with "Press again" or "While it's on" ticked, click **"+ Another for the second text"**. Gear up, gear down.
- **Remove one from the list**: point at it, then click its **"✕"**. It has none? One of your profiles uses it: point at it to see which one.

**You share a profile? Your pictures don't go with it**, as many icon packs can't be passed on. The other person sees your words on the keys. If they add the same
file, the picture is back. "Back up everything", in Settings, does keep your pictures.

## Show a knob's value beside it { #strip }

Each strip is also three small screens, one beside each knob. Same idea again: the data comes from the knob, so the "Screen"
action goes on the knob's axis.

First, make the knob [an axis](buttons-axis.md), "Zoom" for example. Then:

1. On that axis, **"+ Add"**, then **"Screen"**.
2. **"Show on"**: hold **Ctrl** and touch the strip, right beside the knob.
3. Type its name under the picture: "Zoom".

![The strip shows its bar, then the zoom while you turn the knob, then its bar again](img/loupedeck-strip.svg)

On a strip, the value shows when it changes, then the bar comes back after 1.5 seconds. **"Stays after a change"** makes it
longer or shorter. On a key, it stays there all the time.

A strip isn't an LED: **"Color…"** puts one plain color behind the words, nothing else lights it.

## Good to know

- **Feel your presses**: **"Buzz on each key"**, in the menu of the Loupedeck's cog on home. A short hum at each press, while
  SideStick is on.
- **The keys and the round buttons are LEDs**, already placed: a color of their own, a [mode's colors](modes.md#leds) or an
  [LED action](led-actions.md). With nothing set, they're dark. A mode's color lights a key's background, never its number nor
  its ring: you can still read it.
- **Too bright at night?** Turn the [brightness](brightness.md) down: the sun at the top right of SideStick.
- **Your finger on a strip** brings its bar back right away.
- **A value that never stops moving**, like an airspeed, hides the strip's bar for good. Put it on a key.
- **Another text in another [mode](modes.md)**: give the key its own "Screen" action in that mode.
- **An axis in a [merge](merge-split.md#merge)**: put the "Screen" action on the merge. It shows the two together, not one of them
  alone.
- **"—" on a screen**: the device or the game that gives the value isn't there.
- **You want to use Loupedeck's own software for a while?** Close SideStick first: it keeps the device as long as it runs.
