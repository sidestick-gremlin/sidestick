# Your first profile { #first-profile }

From an empty home to flying, step by step. A profile is what SideStick does with your devices for a game: which
vJoy device each one feeds, the curves on your axes, what your buttons do.

Every step has its tip in the app too: they show by themselves the first time, and all of them wait in the
**Tutorials** (the "?" at the top right of the window; F1 too), each with "Show me in context". Lost? Start there.

Before you start, the doctor should show nothing red ([The doctor](doctor.md)).

## 1. Make the profile

Home says "No profile yet: click + New to make one." Click **"+ New"** at the top, name it after your game ("Star
Citizen"), then "Create".

The profile is empty: it has no device yet, so it can't switch on. The bottom of the window says so: "profile has no
device yet".

!["+ New", then the profile's name](img/first-profile-new.svg)

*Its tip: "Your first profile".*

## 2. Add your devices

Every device plugged in has a card on home. A grayed card with a dashed outline isn't in this profile yet.

- **"Add all 3 devices to the profile"**: the quickest, when you use them all.
- Or one at a time: the green **⊕** at the right of a card.

A card in the profile says "used". Changed your mind? The red **⊖** that shows when you hover over a card takes it
out again.

**A device you don't always plug in** (rudder pedals you take out for some games): tick **"Optional"** on its card.
The profile then runs without it, it only shows orange when it's missing.

!["Add all…" or a card's green +](img/first-profile-add.svg)

*Its tips: "Add your devices", "Your devices".*

## 3. The pre-map

Your devices are in, but they drive nothing yet: "profile drives nothing yet: use Pre-map". The **"Pre-map"** button
is lit.

The pre-map gives each device a vJoy device of its own and maps everything straight across: axes to axes, buttons to
buttons, hats to hats. Your stick's button 5 becomes vJoy button 5. It's the base you'll change on top of.

Click "Pre-map": a line per device, with the vJoy device it gets. Nothing changes until **"Do it"**. Ctrl+Z on home
undoes it all.

**When a vJoy device is missing or too small** for your device, the pre-map offers to set it up: "Let SideStick do
it". **Close your games first**: Windows then asks for admin rights, for this step only, and the vJoy driver restarts
for a few seconds. vJoy's setup is saved to `Documents\SideStick backups` before each change. Prefer doing it
yourself? "Open vJoy's settings".

- **"Ignore"** on a line leaves that device unmapped: you map it by hand.
- Each vJoy device gets a different number of buttons, so you can tell them apart in your game's options.
- A device moved to a vJoy device the game doesn't know yet means binding it in the game: the pre-map says so.

**Your vJoy devices not in the order you want, or swapped in your game** (after a Windows update or a replug, say)?
No problem: switch off, open "Pre-map" again (it's always there while Off), put the devices on each other's vJoy
device and "Do it". Everything a device does goes with it: its curves, modes and macros stay, its axes and buttons
keep their numbers, and your game finds them back where they were. No rebinding.

![The pre-map: each device and its vJoy device, then "Do it"](img/first-profile-premap.svg)

## 4. A curve on an axis

Open a device (a click on its card): one line per input, what it drives on the right. Double-click an axis's line
(or "Edit…" in its right-click menu) to open its curve.

A few things worth trying on a stick's X and Y:

- **"Center deadzone"**: a little dead space around the center, so a stick that doesn't center perfectly sends
  nothing at rest.
- **"Curve"**, "soft center": finer moves near the center, full speed at the ends. "Softness" sets how much.
- **"Inverted"**: flips the axis.

Changes apply at once; move your stick and watch the graph follow. Happy with a curve? **"Save as preset"** to reuse
it on other axes ("Load preset").

![The curve editor, "soft center" picked](img/first-profile-curve.svg)

*Its walks: "After the pre-map" (the first time you open a device) and "The curve editor, step by step".*

## 5. A button's action

After the pre-map, each button presses its vJoy button. To make it do something else, click its line, then
**"+ Add"**:

- **"vJoy button"**: another vJoy button.
- **"Key"**: a keyboard key or a combination (Ctrl+F, say), for a game that has no binding for a joystick button.
- **"Mouse"**, **"Macro"**, **"LED"** and more.

"How it acts" sets the behavior: held (as long as you hold it), toggle (press once on, once off), or a click. "Which
presses" lets a button do one thing on a short press and another on a long one. [Buttons](buttons.md) shows them all.

!["+ Add" on a button, then its action](img/first-profile-action.svg)

*Its tip: the second step of "After the pre-map".*

## 6. Finding an input: hold Ctrl

A stick has dozens of buttons: no need to hunt for the right line. **Hold Ctrl and press the button** (or move the
axis) on your device: SideStick goes straight to it. It's the same gesture all over the app, "point at this input":

- **On home**: it opens the device on that input.
- **In a device**: it jumps to its line. Without Ctrl, a press only lights its line up for a moment.
- **In an editor** that needs an input (a macro's step, a condition): Ctrl + press picks it.
- **In the live output** (step 10): Ctrl+click on an output goes to the input driving it.

It works only while SideStick's window is in front, never in game: your presses there are your game's.

## 7. Link the game

**"Games"** on home, then **"Add a game"**: start your game first, it shows at the top of the list, "Link".
Not running? "Browse for the exe…" or "Watch the launch…", which catches the game as it starts.

Once linked, SideStick picks this profile by itself when the game comes in front, while switched on.

!["Add a game": the running game, "Link"](img/first-profile-games.svg)

## 8. Switch on

The switch at the top right: **Off → On**. Your devices now go through your profile to vJoy, and your game sees
vJoy.

- Something red in the doctor: it won't switch on yet. Something orange: it asks first ("Switch on anyway", "Open
  the doctor").
- While On, everything you change applies live.

*Its tip: "On and off".*

## 9. The tray icon

A dot by Windows' clock: gray when Off, green when On, another color when something needs a look. A click opens
SideStick, a right-click has "Switch off", "Startup" and "Quit".

Closing the window while On asks "Quit SideStick?": **"Go to the tray"** keeps it running without its window.
That's how to play: the window away, SideStick in the tray.

**"Startup"** sets how it starts: switched on at once, straight to the tray. Handy once your profile is done.

## 10. Bind in the game

In your game's options, bind each action as usual: press the button, move the axis. The game sees vJoy, not your
devices: that's right.

- **The live output** (the "((•))" button by the switch, while On) shows what each vJoy device sends: handy to see
  what the game should get. Ctrl+click on an output jumps to the input driving it.
- **Your real devices showing up in the game too?** HidHide doesn't hide them yet: the game then sees each press
  twice ([HidHide](hidhide.md#devices-hidden)).
- **The game mixes up your stick and throttle?** Swap their vJoy devices in the pre-map (step 3), no rebinding.
- **Which input sends that?** Hold Ctrl and press it in SideStick (step 6).

## 11. Tune by feel: hold inputs { #hold-inputs }

Some settings are hard to get right by numbers: where a zone should start, how soft a curve should be. Find them
by feel instead, while switched on, even in the game:

1. Move your stick to where "it should trigger here" and hold it there.
2. Press **Ctrl+Shift+A**: SideStick holds every axis where it is. A short rising sound says so, and your devices'
   LEDs blink orange.
3. Let go of the stick. Your game still gets the held position, as if your hand were there; your buttons stay
   live.
4. Tune in SideStick with both hands. On a zone, **"Edge here"** moves the zone so its nearest edge sits on the held
   position, in one click. What you change shows at once, in the game too.
5. **Ctrl+Shift+A** again lets go (a falling sound): the axes ease back to your stick, no jump.

You can't forget it: the top of the window says "Inputs held: Ctrl+Shift+A to let go", and SideStick lets go by
itself when you switch off, change profiles or send the window to the tray.

The combination uses the key where A sits on a QWERTY keyboard (Q on an AZERTY one): SideStick shows your own
letter. Each time you switch on, a notification reminds you of it. If another program already uses it, SideStick
says so ("… isn't free for Hold inputs"). To change it, press **F3** (the **App signals** tab): on the Inputs held
row, click **Change…** and press the new combination, Ctrl or Alt with a letter, a digit or F1 to F24.

Then play. Want the same buttons to do more, later on? That's what [modes](modes.md) are for.

Something feels off afterwards? The doctor's "Last session" says how it went, and
[a report](report.md) tells us.
