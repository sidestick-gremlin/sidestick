# Microsoft Flight Simulator { #msfs }

The Microsoft Flight Simulator add-on tells SideStick what your aircraft does: the gear, the parking brake, the
autopilot, the flaps, what kind of aircraft you fly. Your profile reacts to it like to a button or an axis: an LED
that shows the gear, a zone on the flaps, a different setup for each aircraft. It works with MSFS 2020; 2024 should
work the same (not checked yet).

## Installing it { #install }

Switch off, then **Settings** (the cog at the top right) › **Add-ons** › **Add** beside MSFS. Its card shows on home,
"Microsoft Flight Simulator telemetry", like a device's. Click its green **+** to add it to your profile.

The add-on starts when you switch On and waits for the sim: the doctor's Add-ons line says "Waits for …" until the
sim runs (see [Add-ons](addons.md)).

**When a new one comes**, [update it](addons.md#update) in the same place. A PC without internet: [from its zip](addons.md#zip).

**"Can't find SimConnect"**: the add-on talks to the sim through SimConnect, a file the sim installs. If it isn't where
the add-on looks, click **Find it…** and point at `SimConnect.dll`. SideStick keeps that place.

**If something's wrong**, tell us with [a report](report.md). The add-on also writes down what the sim tells it and what it sends:
`msfs.log` and `msfs-before.log`, its last two runs, in `%APPDATA%\SideStick\logs`. The name of your Windows folder is left out. They stay on your PC unless you
attach them, which helps a lot on MSFS 2024: nobody has checked it yet.

## Reading more of the sim { #more }

The add-on's list has the basics. For anything else the sim knows, click its card, then **+ Add…** under its list: the
name field lists the sim's variables by category, or finds one as you type a part of its name ("gear", "rpm"). Each
shows its unit, and the **ⓘ** opens Microsoft's page about it. Pick one and SideStick fills in its unit (and No and Yes
for an on/off one). Some come once per engine or per light: "GENERAL ENG RPM:1" is the first engine, change the number
for another. A name the list doesn't have, like an aircraft's own `L:` variable, works too: type it in full.

## One profile for all your aircraft { #game-states }

The actions page's **Game states** tab (beside Modes, once the add-on is in the profile) holds a setup per kind of aircraft: "Twins", "Helicopters". Each
says what it's used for ("Airplane piston 2", "Helicopter") and changes only what differs from Default. When you
change aircraft, SideStick picks the first one in the list that matches; when none does, Default runs. Its gear opens
the editor: the order is the priority, the top one wins when two match.

## Sending to the sim { #output }

The add-on also takes what SideStick sends, with nothing to bind in the sim. Add it to your profile first: the **⊕** on
its card on home. Then **+ Add** lists it:

- **Commands** on a button: **+ Add** › **MSFS** › a category (Gear, Flaps, Lights…) › the command, by the sim's own
  name (`GEAR_TOGGLE`). Its editor says when it's sent: on press, on release or both. On an axis, **+ Add** › **Zone** ›
  **MSFS** sends it as the axis enters the zone.
- **A number, on a button**: the flaps, the brakes, the trims, the autopilot's heading or altitude, the lights. The brakes are
  in the menu from the start, the others come from your catalogue (below). The editor says what the button does:
  **Set to** (it stays there), **Hold at** (from the press to the release) or **Step** (up or down from where the sim
  has it, again and again while held). Each one offers only what makes sense for it. An axis on the same one takes back
  when you move it.
- **In a macro or a cycle**: a macro's **Add entry ›** and a cycle's **Add row ›** list the sim's controls too.
- **More of them, in your catalogue**: the open book on the add-on's card on home or **Manage catalogue…** at the end of
  any MSFS menu. **Add a control…** opens the sim's whole list beside yours: search it (words in any order) and click
  what you want, as many as you like. A name the list doesn't have (an aircraft maker's own) is added from the same
  search field.
- **A number we haven't measured**: SideStick asks **What is it for?**, a button or an axis. For an axis, give the lowest and the
  highest number the sim takes. Not sure of a number? Switch on with a flight loaded: **Try it** sends it while you watch the plane. These are the sim's own
  numbers, not percents.
- **Your categories**: a new control files itself by its name. **Select multiple** moves or removes several at once, a
  category's pen renames it and its bin removes it. **Ctrl+Z** undoes what you did since the window opened.
- **How a control acts**: click it in the catalogue. **Once per press** or **Repeated while held** for a trim.
- **Removing a control breaks nothing**: the buttons using it keep working, it only leaves your menus.
- **Axes** on an axis: **+ Add** › **MSFS** › **Engine** or **Flight controls** › the throttle, the ailerons, the elevator or the rudder, or
  any other control that takes a number (the flaps, a trim wheel). Your curve,
  deadzones and invert apply, the sim's sensitivity doesn't. At Off the throttle goes back to idle, the flaps up,
  the stick's and the trims to the middle. If an axis moves the wrong way on your stick, turn on **Inverted** in its editor.

**Unbind that axis in the sim first.** When the same control is also bound in MSFS (a vJoy axis on the ailerons, say),
the sim's binding wins and SideStick's axis seems to do nothing. In **Controls**, clear that binding: one or the other,
never both.

**Several names for one thing?** The sim often has more than one: `FLAPS_SET` and `AXIS_FLAPS_SET`, three kinds of throttles (`THROTTLE_AXIS_SET_EX1`,
`AXIS_THROTTLE_SET` and `THROTTLE_SET`, each with a 1 to 4 for a single engine). **Add a control…** has them all, as what each moves depends on the
aircraft. Start with the ones in your menus: they worked best on the aircraft we tried. If one does nothing on yours, try its
other name. For a button and an axis on the same thing, pick the same name: the axis then takes back when you move it.

**The lever in the cockpit stays still?** On some aircraft (the TBM 930) the throttles change the power but the lever only follows an axis
bound in the sim. To see it move there, send your throttle to vJoy and bind that axis in MSFS instead. Check that **Range** says
**one-sided** in that axis's editor: at Off it then goes back to 0 %. Centered, it goes back to the middle, which is half power. A
calibrated throttle starts one-sided; one you mapped with SideStick 0.9.2 or before is still centered.

## Waiting for the sim { #waits }

A macro or an LED's list can wait for the sim: in its editor, the **link** at the end of a wait row picks what to wait for
("until Gear handle is down"). Its time counts only while the sim is closed or lost: paused or in its menus, the wait goes
on. It looks at how things are, not at the change: with the gear down already, it goes on at once. If the sim never gets
there, press the button again to start over. To show several outcomes, put LEDs on the add-on's inputs rather than waits
one after the other.

## When the sim fights your controls { #sim-settings }

MSFS has settings of its own between SideStick and the aircraft. When something feels wrong, check SideStick's live
output first (the antenna icon beside the On switch): if what SideStick sends looks right there, the sim does the
rest.

- **The throttle slides back to idle by itself**: that's MSFS's assistance flying for you. In **Options** ›
  **Assistance**, pick the **Hard** preset.
- **One side of an axis is brutal, the other smooth** (a roll harder to the left than to the right): MSFS's own
  sensitivity. In **Controls**, your device, **Sensitivity**: each axis has a "Sensitivity −" and a "Sensitivity +"
  of its own and a Neutral. Put them back to 0 and shape the axis in SideStick instead. One side can be off even if
  you never opened that screen.
- **Where MSFS keeps your controls**: with Steam, in `Steam\userdata\<your number>\1250410\remote`. Microsoft's cloud
  keeps a copy too and may bring back a setup you deleted: change it in the sim rather than deleting files.
