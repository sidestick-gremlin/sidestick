# Cycles { #cycles }

**One button, something else at each press.** First press, the cockpit. Second press, the outside view. Third press, the
map. Then it starts again.

A cycle is a list of rows. Each press sends one row, in turn:

![Three presses send F1, F2 then F3, the next one F1 again](img/cycles-idea.svg)

It's made for whatever has a few positions in your game: views, weapon groups, lights, a landing gear lever with three
positions.

## Make one { #make }

On the button, **"+ Add"**, then **"Cycle"**. It opens empty and "Done" waits for two rows. Here is one with three:

![The cycle's window: three rows numbered 1 to 3, "Add row" and what a press and a hold do](img/cycles-editor.svg)

1. **"Add row ›"**: a vJoy button, a key, a mouse button or a place for [an axis made from a knob](buttons-axis.md#set).
2. **Click what a row sends** to change it.
3. **Drag** a row to move it. Row 1 is the first one sent.

The button already does something, after the pre-map for example? Delete that action, otherwise it goes out at every press
too.

## Lost? Hold it { #hold }

**Hold the button 0.6 seconds or more: it's back to row 1.** Nothing is sent, the next press sends row 1.

![Two presses send F1 and F2, a hold sends nothing, the next press sends F1](img/cycles-hold.svg)

That's why a row goes out **when you let go**: until then, it could still be a hold. The 0.6 seconds are yours to change: the
cog, **Settings**, **Default times**, **"Cycle, hold to go back"**.

## It counts your presses { #counts }

A cycle doesn't see your game. Press F3 on your keyboard and the cycle doesn't know: it goes on from where it was.

So **give each row its own key in your game**: one for the cockpit, one for the outside, one for the map. Then a press always
gives you the view of its row, wherever you were.

**With an [add-on](addons.md) in your profile, a cycle can follow the game.** When the add-on knows the control's positions, the gear up or
down for example, pick it in **"Follows"** at the top of the window. Move the gear with the mouse in the game: the cycle
follows, your next press sends the other position.

## Good to know

- **It starts at row 1** each time its profile is loaded.
- **Two quick presses** send two rows, one after the other. None is lost.
- **A "long press" action on the same button** takes the hold: the cycle no longer goes back to row 1.
- **The same cycle in two [modes](modes.md)**, on the same button: they share their place in the list.
- **Just on and off?** "toggle" does it with one action: see [Buttons](buttons.md#acts).
- **Several things in one press?** That's a [macro](macros.md).
