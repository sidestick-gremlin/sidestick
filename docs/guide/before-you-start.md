# Before you start

## What you need

- Windows 10 or 11.
- Your devices plugged in: sticks, throttles, pedals, button boxes.
- About 15 minutes for the setup. Calibrating each device's axes takes a few minutes more.
- A Windows account that can answer Windows' admin prompt: installing vJoy and HidHide needs it, as do a few
  steps in SideStick (Windows asks you each time).

You also need two free apps, vJoy and HidHide. You don't have to install them first: the doctor (SideStick's
setup checker) tells you what's missing and this guide walks you through each one.

## Unzip and run

1. Right-click the zip, then "Extract All…". Pick any folder you like: your desktop, `Documents`, a games folder.
   Don't run SideStick from inside the zip: Windows would run it from a temporary folder, without this guide
   beside it.
2. Open the folder and double-click `SideStick.exe`.

Nothing is installed.

## What SideStick changes on your PC

All of it, nothing hidden:

- **`%APPDATA%\SideStick`** (paste that into File Explorer's address bar to open it): its settings, your profiles,
  what it learned about your devices (their calibration, their LEDs), its session logs and crash files.
- **`Documents\SideStick backups`**: vJoy's setup, saved each time before SideStick changes it (the way back), the
  profiles you export and your setup's backups ("Back up everything" in Settings, the cog at the top right).
- **vJoy's devices**: only when you ask, from the pre-map or "Turn vJoy on". Windows' admin prompt asks you first.
- **Nothing else.** SideStick never changes HidHide (it only opens HidHide's window for you), writes nothing in
  Windows' registry and sends nothing over the internet by itself: each check, download and report is yours to decide.

For the next versions, see [Updating SideStick](updating.md). To remove SideStick later, see [Removing everything](remove.md).

## SmartScreen { #smartscreen }

The first time you run `SideStick.exe`, Windows may show a blue window: "Windows protected your PC". That's
SmartScreen: it warns about any program it doesn't know yet, like SideStick, which isn't signed (signing costs money
every year; most tools of its kind aren't signed either).

1. Click "More info".
2. Click "Run anyway".

Windows remembers it: you won't see this window again for this copy of SideStick. A new version may show it once
more.

![SmartScreen: "More info", then "Run anyway"](img/smartscreen.svg)

## Smart App Control { #smart-app-control }

Smart App Control is a Windows 11 protection that blocks programs that aren't signed. Unlike SmartScreen, it gives
you no "Run anyway": while it's on, SideStick can't start. Windows 10 doesn't have it.

**Is it on?** Open Windows Security (search for it in the Start menu), then "App & browser control", then "Smart
App Control settings". It says On, Evaluation or Off.

- **Off**: nothing to do.
- **Evaluation**: Windows is still deciding whether to turn it on for your PC. It blocks nothing meanwhile, but it
  may turn itself on later: then it's the same choice as On.
- **On**: SideStick can only run if you turn it off.

**What turning it off costs.** Smart App Control is one more safety net against unknown programs. Turned off,
Windows still has its antivirus (Microsoft Defender) and SmartScreen, but programs that aren't signed can run again,
SideStick and others. Only turn it off if you're comfortable with that.

**Turning it back on.** On a Windows 11 that's up to date (from the April 2026 update), you can turn it back on later
in the same place. On an older Windows, turning it off is for good unless you reset Windows: update Windows before you turn it off.
While SideStick is on your PC, turning it back on blocks SideStick again.

It's your choice. If you'd rather keep Smart App Control on, SideStick can't run on this PC for now.
