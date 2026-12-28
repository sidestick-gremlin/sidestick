# The doctor

The doctor is SideStick's monitor. It looks at everything SideStick needs (vJoy, HidHide, your devices,
their LEDs and more) and says in plain words what's wrong and how to fix it. It never changes anything by itself:
you do, with its help.

## Where to find it

At the bottom left of SideStick's window, a few words say how your setup is:

- "setup OK": nothing to fix.
- "setup needs your attention": something to look at, but SideStick works.
- "setup broken: needs a fix": something stops SideStick from working.

Click them to open the doctor. Its window opens only while SideStick is switched off: while it's on, the words
still change; the window waits until you switch off.

## Its window

At the top, a stethoscope in the setup's color and a summary: "All good", "2 things to fix", "1 note". "Done", on
the right, closes the window.

Under it, one line per part of your setup, always in the same order: vJoy, HidHide, Devices, LEDs, Add-ons (when
your profile uses one: see [Add-ons](addons.md)), Administrator, Checkup. Last session shows at the top when there's
something to say about it. Each line has its sign on the left,
its name and a short state on the right ("1 vJoy device, maintained version", "4 online").

A line with something to see has a button:

- "Fix": something red to fix.
- "Review": something orange or yellow to look at.
- "See": only notes, nothing to do.
- "Run": the checkup, on its own line ([The checkup](checkup.md)).

Click the line to open its cards below it: one card per problem, the worst first. Each card says what's wrong, what
to do and, when it can help, has a button that does part of it for you ("Turn vJoy on", "Copy path and open
HidHide", "Open the pre-map"…). This guide has a section for each card.

A line can also say "waits for vJoy" (or HidHide), with a gray ring: it can't be checked until that part works. Fix
the one it waits for first.

## Its colors

Each level has its color and its sign, so you can tell them apart even if colors are hard to see:

| Sign | Color | Means | Switching on |
|---|---|---|---|
| <span class="level-red">ⓧ</span> | <span class="level-red">Red</span> | It won't work. | Can't switch on yet. |
| <span class="level-orange">⚠</span> | <span class="level-orange">Orange</span> | It works, but something changed or is off. | SideStick asks first. |
| <span class="level-yellow">➜</span> | <span class="level-yellow">Yellow</span> | It works, but probably not as you meant: you can fix it. | Switches on. |
| <span class="level-gray">ⓘ</span> | <span class="level-gray">Gray</span> | A note: nothing to do. | Switches on. |
| <span class="level-green">✓</span> | <span class="level-green">Green</span> | It works. | Switches on. |

One red is softer: a device of your profile that isn't plugged in. SideStick then offers "Switch on anyway", and
the rest of your profile works without it.

## It checks again by itself

You don't need to tell the doctor to look again. It checks:

- each time SideStick starts,
- each time you plug in or unplug a device,
- each time its window opens or you come back to it.

So you can fix something in vJoy or HidHide, come back to SideStick and see the line change. When something gets
fixed, a green notification says so ("vJoy: fixed").

## The first run

The first time you start SideStick, the doctor opens by itself: "Welcome! First, a look at your setup. Fix what's
red, the top one first."

Go down the lines from the top: the first "Fix" is always the one to do first, since the lines below often wait
for it. This guide follows the same order: [vJoy](vjoy.md), then [HidHide](hidhide.md), then
[your devices](devices.md).

- Once nothing is red, "Continue" takes you to your first profile ([Your first profile](first-profile.md)).
- Not now? "Close for now" closes the doctor. SideStick stays usable, but can't switch on while something is red,
  and the doctor opens again at the next launch.

The doctor also offers your devices' setup (calibrating their axes, showing SideStick where their LEDs are) and
the checkup. They're your choice, though we strongly recommend them: "Later" leaves them for another time, as a line in the doctor.
