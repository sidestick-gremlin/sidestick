# Updating SideStick

When a new version is out, SideStick can fetch it and put it in place. **It never does it by itself**: you read what's new,
then you decide.

## Is there a new version?

Open **Settings** (the cog at the top right) › **Updates**:

- **Check for updates** asks right away, for SideStick and your add-ons.
- **Check when SideStick starts** asks each time you open it. It's off until you tick it.

A check asks our web page which versions are out. Nothing about you, your devices or your profiles is sent.

When there's a new version, a blue **Update to …** shows in the title bar, beside the version you have.

## Update { #update }

1. Switch off: SideStick never updates while it's On.
2. Click the blue **Update to …**. It shows what's new since your version, the versions you skipped included.
3. Click **Update**.

SideStick downloads the new version and checks that it's really ours. It saves your profiles and settings in
`Documents\SideStick backups`, closes then opens again by itself, switched off. That takes a few seconds.

**Later** closes the window, the blue button stays. **Skip this version** hides it until the next version.

Your profiles, your settings and your calibrations stay as they are. SideStick stays in the same folder under the same
name, so your shortcuts and HidHide's whitelist still work.

## When it doesn't work { #trouble }

SideStick says why. If something goes wrong halfway, it puts every file back and opens the version you had.

- **"SideStick can't write in its own folder"**: it's in a folder Windows protects, like `Program Files`. Update by hand or
  move SideStick to a folder of yours (then put it on [HidHide's whitelist](hidhide.md) again).
- **"Windows won't run the new version"**: an antivirus or Smart App Control blocks it. See
  [Before you start](before-you-start.md#smart-app-control).
- **"Another SideStick runs from the same folder"**: close it, then try again.
- **"What came back isn't what we published"**: the download was changed on the way. Nothing was changed on your PC. Try
  again later. If it says so again, [tell us](report.md).

## By hand { #by-hand }

It always works, from any version. **SideStick 0.9.0 can't update itself**: it needs this once.

1. Quit SideStick: right-click its tray icon, then **Quit**.
2. Download the zip from [our releases](https://github.com/sidestick-gremlin/sidestick/releases/latest).
3. Right-click the zip, "Extract All…" and pick the folder SideStick is in. Windows asks: "Replace the files".

Keep the same folder, so HidHide still knows SideStick.

## Going back

There's no button for it. Unzip the older version over the new one, by hand as above. A new version may write files the
older one can't read: if so, use **Restore…** in Settings with the backup made before the update.
