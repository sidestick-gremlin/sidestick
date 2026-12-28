# Macros { #macros }

**One press plays a whole sequence for you.** The gear goes down, a moment later the lights come on and your hands never
left the stick.

A macro is a list of steps: keys, vJoy buttons, the mouse, even another button of your own devices, with waits between
them. One press, then it runs on its own:

![One press on your button, then G, a wait and Shift + L play one after the other](img/macros-run.svg)

## Make one { #make }

On the button, **"+ Add"**, then **"Macro"**. The steps play from top to bottom:

![The macro's window: the steps, the buttons to build or record them, the repeat](img/macros-editor.svg)

**Build it step by step:**

1. **"Add entry ›"**: pick what the step presses. Ctrl + press on your device adds that button.
2. **"Add wait"**: a pause, for a game that needs a moment.
3. **Drag** a step to move it.

**Hold a key while another one plays**, Shift + L for example: add LShift, add L, then drop L *onto* LShift.

![L dragged onto LShift, then LShift held while L plays](img/macros-hold.svg)

A frame around LShift: it will be held. Only a line above or below it: L moves there, nothing is held.

**Or play it yourself:** **"Record"**, then press your keys and buttons as you would in the game. Your timing is kept.
**"Use default timings"** makes it quick and regular. Recording works while SideStick is off, so nothing reaches the game.

**"▶ Try it"** lights up each step in its own time and sends nothing. It's safe, even with an Alt+F4 in the list.

## How long each step lasts

A step presses for 90 ms, about a tenth of a second, then lets go for as long before the next one. A time shown faint is
the default. Does your game miss a key? Type a longer time on that step. It misses them all? Make the default longer, for
every macro: the cog, **Settings**, **Default times**, **"Macro tap"**.

## Repeat it { #repeat }

At the bottom of the window, **"repeats"** instead of "runs once", then how often and until when:

![The three ways to stop a repeat: pressed again, let go, a number of times](img/macros-repeat.svg)

A repeat always finishes the run it's in. Changing [mode](modes.md) stops it too.

*Flying online? Look at the game's rules first: some don't like a macro that repeats on its own. SideStick gives you
the tools, not abusing them is your responsibility.*

## The same macro on several buttons

**"Save as preset"** gives it a name. **"Load preset"** puts it on another button, in any profile. Change the preset and they
all follow. "Detach" gives a button its own copy. The repeat stays each button's own.

## Good to know

- **A macro runs to its end.** Letting go of the button doesn't stop it, pressing again while it runs does nothing.
- **Leaving the game stops it**, if the profile is linked to one: everything it held is let go. So does switching to another
  profile.
- **A macro can't change mode**, even by pressing a button that does.
- **With an [add-on](addons.md)**, a wait can watch the game: "until the gear is down" instead of guessing how long it takes.
