# Add-ons

A game telemetry add-on tells SideStick what happens in a game: the gear going down, the speed, the ship's hull.
Your profile can then react to it like to a button or an axis. Each add-on is a small program of its own, made for one
game: SideStick starts it when you switch On and your profile uses it; it stops when you switch Off.

The first one: [Microsoft Flight Simulator](msfs.md). SideStick runs only its own add-ons: never while it runs as
administrator.

## Adding one { #add }

1. Switch off.
2. **Settings** (the cog at the top right) › **Add-ons**: the list shows every add-on your SideStick can run.
3. Click **Add** beside the one for your game. SideStick downloads it, checks that it's really ours and puts it in place.
4. On home, click the green **+** on its card: it's in your profile.

## Updating one { #update }

**Check for updates**, in Settings › **Updates**, asks for SideStick and your add-ons at once. When a newer one is out, its line in
Settings › **Add-ons** says so ("1.0 is out"): click that to read what's new, then **Update**. The one you had goes to the
Recycle Bin. The controls and names you added stay.

"1.1 needs a newer SideStick": click **Get SideStick…** beside it to [update SideStick](updating.md) first.

**What you have** shows there too: click an add-on's version to read what's new in it. **Remove** sends it to the Recycle Bin,
once you've said yes: the controls and names you added stay, the profiles that use it wait until you add it again.

**What SideStick asks for**: a click on Add, Update or Check for updates asks our web page which versions are out, then GitHub for
the download. So does each start of SideStick, for the versions only, if you ticked "Check when SideStick starts". They see your PC's internet address, as any website does. Nothing about you, your devices or your profiles is sent.

## From a zip { #zip }

For a PC without internet or to go back to an older version. Download the zip from [our add-ons page](https://sidestick.ktall.org/addons/) and
don't unzip it:

1. Switch off.
2. **Settings** › **Add-ons** › **Add from a zip…**, then pick the zip.
3. SideStick says what it is and what changes. Click the button if that's what you want.

"This add-on's zip is damaged" means the download was cut short: download it again.

## An orange line in the list { #wrong }

- **"Its program is missing"** (an antivirus took it, most likely), **"It can't be read"** or **"You have it twice"**: click
  **Add again**, SideStick puts it right.
- **"That didn't work"**: your PC couldn't reach our page or GitHub. Check your connection, then try again.
- **"What came back isn't what we published"**: SideStick threw it away and changed nothing. Try again later. If it stays,
  [tell us](report.md).

## The doctor's Add-ons line { #addons }

The line shows only when your profile uses an add-on or the add-ons folder holds something SideStick won't run. One
row per add-on, saying where it stands:

- **"Waits for …"**: its game isn't running yet. That's the usual case before a flight: it connects by itself once
  the game runs. Information only.
- **"Crashed: starting it again"**: SideStick starts it again after 3 s, 6 s then 15 s, so a small crash passes
  without you noticing (much).
- **"Stopped"**: it crashed a third time, so SideStick stopped starting it. Click **Start it again**. If it keeps
  crashing, [send us a report](report.md).
- **"Off while SideStick runs as administrator"**: SideStick never starts an add-on as administrator (the add-ons
  folder is yours to change, so its programs get no more rights than you). Start SideStick normally: see
  [Administrator](administrator.md).
- **"Can't start"**: its program isn't in its folder or isn't the one its list names. **Open the add-ons folder**
  to see what's there or put it back with [Add again](#wrong) in Settings.
- **"Too old for this SideStick"** or **"Needs a newer SideStick"**: the add-on and SideStick don't speak the same
  version. [Update the add-on](#update) or [SideStick](updating.md).
- **"No data from … server"**: the add-on and the game run but the game's server sends nothing. If it lasts (a server
  down until further notice), take the add-on out of your profile for now.
- **"The profile reads names … doesn't have"**: a typo or a name a game update changed. What reads it stays off
  until the name exists again.

These are red when your profile requires the add-on and orange when it's optional (its card's "Optional" tick). None
of them stops Switch on: the game starts after it.

**A folder SideStick won't run** shows in orange, naming it: its `addon.toml` doesn't read, it isn't one of
SideStick's add-ons or two folders hold the same add-on (keep one). It most likely got there by mistake: **Delete it**
moves it to the Recycle Bin (restore it from there if you need it back).
