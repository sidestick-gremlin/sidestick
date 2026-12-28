# The last session { #last-session }

At the top of the doctor's window, "Last session" says how SideStick ended last time. A green check: it ended
normally, nothing to see. Otherwise a card says what happened, and the doctor opens by itself to show it once you
switch off.

## What the card can say

### "The last session crashed"

Something went wrong inside SideStick and it stopped. It wrote what happened in a crash file. "And 2 more crashes
before it." counts the earlier ones you haven't seen yet.

### "The last session switched off by itself"

SideStick stopped on purpose, to be safe: a part of it crashed twice, the window crashed several times in a short
while, or vJoy stopped answering. The card says which. Each time, your controls were released first: no key or
button stays held.

### "The last session didn't end normally"

No crash was recorded: the PC likely restarted or lost power. Nothing to send: it's only a note.

## When it happens while you play

If SideStick switches off by itself in the session you're in, "This session" shows above "Last session", in red,
with the same words. A red notification tells you at once. Switching on again starts afresh.

## Its buttons

- **"Show in folder"** (a crash): opens the folder with the crash file, `%APPDATA%\SideStick\crashes`.
- **"Send a report…"**: the best way to help us fix it ([Sending a report](report.md)). The crash file goes with
  it.
- **"Got it"**: you've seen it. The card turns into a gray note and the doctor doesn't open for it again.
