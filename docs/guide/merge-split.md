# Merge and split axes { #merge-split }

**Merge** makes one axis out of two. **Split** makes two axes out of one. You need them when your devices and your
game don't count the same way:

- Your pedals have two toe brakes, the game wants one rudder: **merge** them.
- You have one throttle, the game wants forward and reverse thrust apart: **split** it.

![Two axes into one, then one axis into two](img/merge-split-idea.svg)

## Merge { #merge }

In the list of inputs, the **"···"** at the right of an axis's line, then **"Merge with another axis…"**:

![The axis's "···", then the merge's window](img/merge-window.svg)

1. **Name** it after what it becomes: "Rudder" says more than "Merge".
2. **Hold Ctrl and move** the other axis: it fills the second line. It's the same gesture as everywhere in SideStick.
3. Pick **how they combine**, then "Done".

### How they combine

Here with the first axis pushed to 70 % and the second to 30 %:

![The two ways, each with its result](img/merge-how.svg)

- **One each way**: the first pushes one side, the second the other. Both at once cancel out. Two toe brakes as a
  rudder.
- **The one pushed furthest**: either one drives it. Two toe brakes as one brake.

A knob that adds a little to your stick isn't a merge, it's a [trim](trim-saturation.md#trim).

### What becomes of the two axes

The merge is an axis like any other: it has its own actions, with a curve or [zones](zones.md) if you want. They show on
both axes, whose lines now have a green **"⇄ Rudder"** button.

- **It starts with a copy** of what the axis you started from was doing.
- **Nothing is lost**: what each axis did on its own is kept aside. "Delete merge…" in the green button's menu brings
  it back.
- **[Modes](modes.md)**: it's merged in all of them. "Not merged in this mode", in the same menu, gives you the two axes
  back in one mode.

### "Merge them?" in yellow

Two axes that send to the same vJoy axis don't add up: the last one always wins and the other never counts. SideStick
shows it in yellow and offers **"Merge them?"**: the one pushed furthest then drives it.

## Split { #split }

Open the axis, then **"+ Add"** and **"Split axis"**:

![The split's window: the yellow handles, the two parts](img/split-window.svg)

- **The yellow handles** set where the axis is cut. If your throttle has a notch, put the cut there. A small gap between
  the two makes it easier to rest in the middle.
- **The white ends** cut off what you don't want to use at each end.
- **Each part is a full axis**: at rest at the cut, full at its end. The further back you pull, the more reverse.
- **Its output**: a click on "→ vJoy…" picks another one.

After "Split", each part is a line of its own in the axis's actions, with its own curve.

**The high half keeps the output you had.** Your thrust stays where the game knows it: only the reverse is new to bind. If
your axis was inverted, the low half keeps it.

**Its old curve goes**, made for the whole axis: give each half its own. Ctrl+Z brings everything back.

## Good to know

- **Your game has to know the new axes**: bind them in its options, as for [any other](first-profile.md).
- **A split or a zone?** Each part of a split is still an axis. A [zone](zones.md) is a button. To press something at the
  end of your throttle, you want a zone.
- **One of two merged devices unplugged?** The merge goes on with the other one.
