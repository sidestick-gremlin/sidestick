# Add-ons

A game telemetry add-on tells SideStick what happens in a game: the gear going down, the speed, the ship's hull.
Your profile can then react to it like to a button or an axis. Each add-on is a small program of its own, made for one
game: SideStick starts it when you switch On and your profile uses it; it stops when you switch Off.

The first one: [Microsoft Flight Simulator](msfs.md). SideStick runs only its own add-ons: never while it runs as
administrator.

## Adding or updating one { #add }

!!! note "Coming soon"
    No add-on to download yet: the first one comes out a little after SideStick 0.9.

Each add-on is a download of its own, a zip beside SideStick's. Don't unzip it:

1. Switch off.
2. **Settings** (the cog at the top right) › **Add-ons** › **Add from a zip…**, then pick the zip.
3. SideStick says what it is and what changes. Click **Add** or **Update**.

An update sends the old one to the Recycle Bin. The controls and names you added stay. If an update goes wrong, pick the
older zip the same way: SideStick asks, then goes back to it.

**What you have** shows in the same place, each add-on with its version. Click the version to read what's new in it.
**Remove** sends the add-on to the Recycle Bin, once you've said yes: the controls and names you added stay, the profiles
that use it wait until you add it again.

An orange line says when something is wrong with it: its program is missing (an antivirus took it), it can't be read or you
have it twice. **Add from a zip…** on that line puts it right.

"This add-on's zip is damaged" means the download was cut short: download it again.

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
  to see what's there or [add it again](#add) from its zip: "Replace it" puts it back.
- **"Too old for this SideStick"** or **"Needs a newer SideStick"**: the add-on and SideStick don't speak the same
  version. **Check for updates** in Settings (the cog at the top right): see [Updating SideStick](updating.md).
- **"No data from … server"**: the add-on and the game run but the game's server sends nothing. If it lasts (a server
  down until further notice), take the add-on out of your profile for now.
- **"The profile reads names … doesn't have"**: a typo or a name a game update changed. What reads it stays off
  until the name exists again.

These are red when your profile requires the add-on and orange when it's optional (its card's "Optional" tick). None
of them stops Switch on: the game starts after it.

**A folder SideStick won't run** shows in orange, naming it: its `addon.toml` doesn't read, it isn't one of
SideStick's add-ons or two folders hold the same add-on (keep one). It most likely got there by mistake: **Delete it**
moves it to the Recycle Bin (restore it from there if you need it back).
