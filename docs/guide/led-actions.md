# LED actions { #led-actions }

**Press a button, light an LED.** Its own, another one, a whole group, even on another device. It tells you what's on
without a look at the screen: master arm, landing gear, lights.

![Master arm off, the LED has the mode's color; master arm on, it's red](img/led-actions-idea.svg)

When the action lets go of the LED, it shows **what's under** again: the color of the mode you're in, else the
device's own.

Your device's LEDs have to be [set up](leds.md#leds-set-up) first. It's done once, for every profile.

## Make one { #make }

On the button, **"+ Add"**, then **"LED"**:

![The LED window: when it plays, the LED, its color](img/led-actions-editor.svg)

1. **Click the LED's name**: your device's LEDs open under it. A click on an LED or on a group's name adds it, another
   click takes it out. On a Loupedeck's key or round button, it's "This key" to start with: its own light.
2. **Click the color** to pick another one. **"Slow"** and **"Fast"** make it blink.
3. **Pick when it plays**: "On each press" or "While held", just below.
4. **"Show on the device"** plays it on your LEDs right away, no need to switch on.

## When it plays { #when }

Here is the same button, pressed twice, with a green LED:

![Two presses and the LED with each choice](img/led-actions-when.svg)

- **While held**: lit as long as the button is pressed. **The one for a switch that stays on**, like a master arm. It's also
  how a new LED on a game's state starts: green while the gear is down.
- **On each press**: the press starts it and it doesn't stop when you let go. A single color stays lit for good: add a
  wait (below) or tick "Press again".
- **"Press again"** ticked: one press lights it, the next one plays the second list. Leave that list empty to turn the
  green off. **The one for a push button** that turns something on and off.

## Several steps { #steps }

Your landing gear takes 4 seconds to come down. The LED can show it: it blinks red while the gear moves, then it's green.

![Blink red, wait 4 s, green: the list and what the LED shows](img/led-actions-gear.svg)

**"Add LEDs"** and **"Add wait"** build the list, from top to bottom. The rule to remember: **a step lasts until the wait
under it. After the last wait, it stays.**

To bring the gear back up with the same button, tick "Press again": blink red, then a wait of 4 seconds. Nothing after
it, so the LED goes back to what's under.

**The LED shows what you pressed, not what the game did.** If the game missed your press, the LED is wrong. With an
[add-on](addons.md) for your game, put the LED on what the game says instead: it follows the game, not your press.

## On a Loupedeck's key { #loupedeck-key }

A key has three parts to light, so there's one more click. The key first, then its part:

![The LED window: a click on the key, then on "Ring" under the LEDs](img/led-actions-key.svg)

**"Background"** is the whole key, **"Data"** the number it shows and **"Ring"** a frame around it. Pick one or several.

You can also start from the key: its "Screen" window [lists all that lights it](loupedeck.md#light).

## Good to know

- **To make an LED go out by itself, put a wait under it.** Green, then a wait of 3 seconds: it's green for 3 seconds, then
  it shows what's under. With no wait under it, "On each press" leaves it lit.
- **On an axis**: make a [zone](zones.md), then "+ Add to zone" and "LED". With "While held", it's lit while your lever is in the zone.
- **One LED action per button**, with as many LEDs and steps as you like.
- **A group and one of its LEDs** in the same action: the LED on its own wins. A red group with one white LED in it, for
  example.
- **The same steps on several buttons**: "Save as preset", then "Load preset" on the others. A change to the preset
  changes them all. With "This key", each of the Loupedeck's keys lights its own.
- **An LED for a [condition](conditions.md#light)** has its own button, "+ Light", in the condition's window.
- **Colors for a whole [mode](modes.md#leds)**: that's its "LED layer", in the tree of modes.
- **Two things want the same LED?** What your game says wins over a button you pressed, as long as
  it says so. [What shows on an LED](leds.md#led-order) has the order.
