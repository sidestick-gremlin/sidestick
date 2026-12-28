# Buttons { #buttons }

Your stick has twenty buttons and your game wants sixty? **One button can do several jobs**: tap it for the lights, hold it
for the landing gear.

And it doesn't have to press a joystick button. **It can press a key, a key combination or the mouse**, for all those things
your game won't let you put on a stick.

![One button: a tap presses a vJoy button, a hold presses a key](img/buttons-hero.svg)

## Tap for one thing, hold for another { #tap-hold }

Click the button's line, then **"+ Add"** for each job:

![The editor of a button's action, "Which presses" on "short press"](img/buttons-editor.svg)

1. Pick what it presses: **"vJoy button"**, **"Key"** or **"Mouse"**.
2. Under **"Which presses"**, choose **"short press"**. "Done".
3. **"+ Add"** again for the second job, with **"long press"** this time.

The button already does something, after the pre-map for example? Set that one to "short press" too, otherwise it goes out
with both.

![A tap and a hold, what each one sends](img/buttons-tap-hold.svg)

**The tap goes out when you let go.** Until then, SideStick can't know if you're going to hold. After 0.3 seconds it's a
hold: it stays pressed until you let go. Too short or too long for you? The cog, **Settings**, **Default times**, **"Long
press"**. For something that can't wait, like a trigger, keep "every press".

## How it acts { #acts }

Your finger does one thing, your game can get another. Here is the same button, tapped then held, with each choice:

![The same two presses, with each "How it acts"](img/buttons-acts.svg)

- **held**: the game gets what your finger does. The usual one.
- **toggle**: one press turns it on, the next one off. For what the game makes you hold and you'd rather not.
- **click on press**: a short click, however long you hold. For a switch that stays on when the game wants a tap.
- **click on release**: the same, when you let go.
- **click on press and release**: a click each way. For a real switch on something your game toggles, like the landing gear:
  one flip lowers it, the other raises it.
- **inverted**: pressed while your button is *not*. It goes with any of the others.

## Keys and mouse { #keys }

**"Key"** shows a keyboard with your own layout. Click a key, with one or two of Ctrl, Shift and Alt if you want. **"Mouse"**
has the buttons and the wheel, one step per press.

- **Keys go to your game only**, if the profile is linked to it: nothing gets typed in your chat when you alt-tab. A profile
  linked to no game types everywhere.
- **Careful with a switch that stays on**: "held", it keeps its key down all that time. Use a click.
- **The game doesn't get your keys?** It may run as [administrator](administrator.md#game-elevated).

## Good to know

- **One button, several outputs at once**: add as many as you like, they all go out.
- **Several, one after the other**: that's a [macro](macros.md).
- **Something else at each press**: that's a [cycle](cycles.md).
- **Light an LED when you press it**: that's an [LED action](led-actions.md).
- **Two buttons for the same thing**: give them the same output. It's pressed while either one is.
- **Still not enough?** A [condition](conditions.md) makes a button do something else while you hold another one. A
  [mode](modes.md) does it for many buttons together.
