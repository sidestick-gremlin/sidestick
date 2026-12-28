# Modes { #modes }

A mode is a new layer: while it's active, your inputs can do something else.

Think of a **sheet of tracing paper**. Lay it blank on your setup: you still see everything underneath and nothing
changes. Then write on a part of it: there, you get what you wrote. Everywhere else, what's underneath still shows
through. Take the sheet off and you're back to what you had.

![Your setup, a blank sheet of tracing paper on it, then a part of it written over](img/modes-paper.svg)

Every profile starts with one mode, "Default", the page under all the sheets. It's enough to fly. Add modes when you
want the same buttons and axes to do more.

A mode is made of three things: its place in the tree, what turns it on and what it changes.

## The tree: where a mode lives

Your modes form a tree. A mode **inherits** from the one above it in the tree: that's the page
its sheet lies on, so it starts with everything that mode does.

Click a device on home, then the **gear** by "Modes" on its actions page:

![The actions page, the gear at the right of "Modes"](img/modes-gear.svg)

The tree opens:

![The tree of modes, Combat selected with its two "+"](img/modes-tree.svg)

- Point at a mode to see its **+** buttons: the one **under** it adds a mode that inherits from it, the one
  **beside** it adds a mode at the same level. Default only has the one under it: every mode inherits from Default.
- **Drag** a mode onto another to make it inherit from that one instead.
- Each mode has a **name** and a **color**. That color marks it everywhere in SideStick.
- The **start mode** is the one the profile starts in: Default, unless you choose another.

## The switch: what turns a mode on

A mode is turned on by a **"Mode switch"** action ("+ Add") on a button or a [zone](zones.md). It's always the last action there.
Pick the mode, then how to switch:

- **"while held"**: active as long as you hold the button, like a Shift key.
- **"toggle"**: one press turns it on, the next one off.
- **"for good"**: active until another switch changes it.
- **"back to parent"**: back to the mode that was active before this one.

![The tree of modes, then a button that switches to one of them](img/modes-switch.svg)

**Several modes at once**: a mode that is held or toggled is one more sheet on top of the pile. Each input does what the
top sheet says. Where that one is blank, the next one down shows through. Switching "for good" replaces the page at the
bottom and leaves the sheets on top.

## What it changes: own or inherited

On the actions page, each button either has **its own** actions in the mode you're looking at or **inherits** them
from a mode above. You only change the few that should do something else. A button's actions are its **stack**, the
word on the buttons below.

### The list: white or tinted

Pick a mode under "Modes". In the list of buttons, a button in **white** has its own stack in
this mode. A button in a **dimmed color** inherits it: the color is the dot of the mode it comes from.

In Default every button is white: there is no mode above it. In Missiles (under Combat, itself under Default),
Button 27 is Missiles' own, Buttons 22 and 25 come from Combat (pink) and the rest from Default (purple), matching
the modes' colors.

![The same buttons seen from Default, then from Missiles](img/modes-list.svg)

### A white button: change it right here

Click it: the line under its name has the color of the mode you're in, like the mode's name at the top. The stack
is this mode's: change it as you like. The modes under this one that inherit the button change with it.

![Button 27 in Missiles: its own stack, Missiles' color line](img/modes-own.svg)

### A tinted button: three ways to change it

Click it: it says where its stack lives ("from Combat") and its line has that mode's color. To change it, pick one:

- **Edit anyway**: takes you to Combat to change the stack there. Every mode that inherits it changes too, Missiles
  included.
- **Copy stack**: gives Missiles its own copy, to change without touching Combat.
- **New stack**: gives Missiles its own empty stack, to start from nothing.

![Button 25 in Missiles: from Combat, the three buttons](img/modes-inherited.svg)

### After "Copy stack"

The button turns white and its line takes Missiles' color: the stack is Missiles' own now. Combat keeps its version
and the other modes under Combat still follow it.

Changed your mind? **"Use Combat's stack"** removes the copy: the button follows Combat again.

![Button 25 after "Copy stack": white, Missiles' own](img/modes-copied.svg)

The rule to remember: **white is this mode's own, a color is borrowed from the mode of that color.**

## Its LEDs: which mode am I in? { #leds }

A mode can give your device's LEDs their colors. A look at your throttle and you know which mode you're in, without
the screen.

It works like the rest, with the tracing paper: an LED you color in a mode is that mode's own, the others show what's
underneath.

![The same six LEDs in Default, in Combat, then in Missiles](img/modes-leds.svg)

1. In the tree, click the mode, then **"LED layer"** on the right.
2. Click an LED or a group's name, then pick a color.
3. **"Clear"** takes the color off: what's underneath shows again.

The line under the color says where it comes from: "set here" or "from Combat".

- **You choose these colors yourself.** The mode's color in the tree only marks it in SideStick.
- **A button that lights an LED wins** over the mode's colors: see [LED actions](led-actions.md). The LED layer then says
  "Shown by Button 5 here".
- Your device's LEDs have to be [set up](leds.md#leds-set-up) first.
