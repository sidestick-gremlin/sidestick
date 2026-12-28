# Removing everything { #remove }

Nothing is installed, so removing SideStick is deleting what it wrote. Here's every place, nothing hidden.

## 1. Quit SideStick

Its tray icon (by the clock), then Quit.

## 2. Delete its folders

- **The folder you unzipped it into**: `SideStick.exe`, this guide and the change log.
- **`%APPDATA%\SideStick`** (paste that into File Explorer's address bar): its settings, your profiles, what it
  learned about your devices, its logs and crash files.
- **`Documents\SideStick backups`**: vJoy's setups saved before each change, your exported profiles and your setup's backups. Keep it if
  you may come back, or want vJoy's old setup at hand.

## 3. Take it off HidHide's whitelist

Open HidHide's configuration, the "Applications" tab: select `SideStick.exe` and remove it.

**Then look at the "Devices" tab.** A device you hid for SideStick stays hidden from every game until you untick
it there. If you go back to playing without a remapper, untick your devices, or games won't see them.

## 4. vJoy's devices (if you're done with them)

The vJoy devices you added with SideStick's pre-map stay: a game bound to them still expects them, and another
remapper (Joystick Gremlin) can use them. If nothing else uses them, remove or shrink them in vJoy's own
configuration tool.

## 5. vJoy and HidHide themselves (only if nothing else uses them)

Both are separate programs, installed by you: SideStick never removes them. If no other program or game needs
them, uninstall them from Windows' Settings, "Apps". Joystick Gremlin and many other tools use both: if you're
going back to one of those, keep them.
