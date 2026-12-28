# HidHide

Without HidHide, your game sees each of your devices twice: the real one and the vJoy device SideStick feeds.
Every input then counts twice, once raw and once through your profile. HidHide hides your real devices from games.
SideStick still sees them because it's on HidHide's whitelist: the list of programs HidHide doesn't hide them from.

HidHide is free, by Nefarius. SideStick never changes HidHide's settings: you do, in HidHide's own window. The
doctor's buttons only open it for you.

**The order matters:** put SideStick on the whitelist first, then hide your devices. Hide them first and SideStick
loses them too, until it's on the whitelist.

## HidHide installed { #hidhide-installed }

### "HidHide isn't installed"

This card is red: SideStick doesn't switch on without HidHide, since games would see your devices as well as vJoy.

1. Open [HidHide's releases page](https://github.com/nefarius/HidHide/releases).
2. Under the latest release, download the installer and run it. Windows' admin prompt asks you first.
3. Follow the installer to the end and restart Windows if it asks.

### "HidHide isn't running"

HidHide is installed but its driver isn't loaded. Restart Windows. If it's still not running, install HidHide
again, as above.

### "HidHide didn't answer"

Your devices work, but SideStick can't tell whether games still see them. SideStick asks again by itself. If the card stays, restart Windows.

## HidHide steady { #hidhide-steady }

### "HidHide didn't answer … times this session"

HidHide stopped answering three times or more since SideStick started or for 9 seconds or more in all. Your devices
kept working, but whether games could see them meanwhile is unknown. Its driver is probably stuck: restart Windows.

"Got it" hides the card until HidHide stops answering again.

## SideStick on the whitelist { #whitelisted }

### "SideStick isn't on HidHide's whitelist"

- **Red**: HidHide already hides devices from SideStick, so SideStick can't read them.
- **Orange**: nothing is hidden yet, but as soon as you hide a device, SideStick won't see it either.

To put SideStick on the whitelist:

1. Click "Copy path and open HidHide" on the card. It copies where `SideStick.exe` is and opens HidHide's window.
2. In HidHide, open the "Applications" tab and click the "+" button.
3. A file window opens: click in its "File name" box, paste (Ctrl+V) and click "Open". SideStick shows in the
   list.
4. Close HidHide's window. SideStick reads HidHide again and your devices show in a few seconds.

![HidHide's Applications tab: "+", then the path pasted and "Open"](img/hidhide-whitelist.svg)

While HidHide's window is open, the card says "HidHide is still open": SideStick can only read HidHide's settings
once its window is closed.

**Moved SideStick's folder?** The whitelist remembers where `SideStick.exe` was. After a move (or a new version
unzipped somewhere else), put it on the whitelist again from its new place. SideStick's [own update](updating.md) keeps it.

### "… hidden by HidHide"

SideStick couldn't read HidHide's settings, but sees that HidHide hides this device from it. Put SideStick on the
whitelist, as above.

## Your devices hidden { #devices-hidden }

### "… isn't hidden from games"

Your profile uses this device, but games see it as well as vJoy. Hide it:

1. Make sure SideStick is on the whitelist ([above](#whitelisted)).
2. Click "Open HidHide" on the card, then open HidHide's "Devices" tab.
3. Tick the device in the list. If it shows more than once, tick each one. **Never tick vJoy's devices**
   ("vJoy - Virtual Joystick"): they're what your games should see.
4. Make sure "Enable device hiding" is ticked, at the bottom.
5. Close HidHide's window: the doctor checks again.

![HidHide's Devices tab: your devices ticked, "Enable device hiding" ticked](img/hidhide-devices.svg)

Hide only the devices you use through SideStick. Your mouse, keyboard, a gamepad you use straight in a game
and the vJoy devices stay as they are.

### "HidHide is off"

HidHide is installed but hides nothing: "Enable device hiding" isn't ticked. Click "Open HidHide", open its "Devices"
tab and tick "Enable device hiding" at the bottom.

### "SideStick couldn't read HidHide's settings"

A note: SideStick can't tell which devices HidHide hides. Click "Open HidHide" and check by hand that your devices
are ticked in its "Devices" tab.

### "HidHide's window is open"

A note: SideStick reads HidHide's settings again once you close its window.

## Keep your other programs working { #other-apps }

Some devices come with their own program: SimAppPro for Winwing's panels, a maker's lighting or update tool. That
program talks to the device directly (its screens, its lights). HidHide hides a device from every program not on
its whitelist, so it hides it from that program too.

- **SideStick doesn't use the device** (a panel its own program drives): don't hide it. Nothing else to do.
- **SideStick uses it too**: put that program on HidHide's whitelist, the same way as SideStick
  ([above](#whitelisted)), with its own `.exe`. To find it: right-click the program's shortcut, then "Open file
  location".

Then let only one of them act on each button: bind it in SideStick or in the other program, not both. Otherwise
the game gets it twice.

### Winwing and SimAppPro { #simapppro }

Winwing's devices come with **SimAppPro**: it drives their panels' screens and lights, follows the plane in the sim
and sets the devices up. It needs to see the devices, so when HidHide hides one from it, SimAppPro loses it.

**A panel SimAppPro drives** (an autopilot panel, EFIS panels, a CDU): leave it to SimAppPro. Don't hide it and
don't add it to your SideStick profile. Its screens and lights keep working as before.

**A Winwing stick or throttle you use through SideStick**: hide it, as any other device ([above](#devices-hidden)),
**and put SimAppPro on HidHide's whitelist**, so SimAppPro still sees it:

1. Find SimAppPro's `.exe`: right-click its shortcut, then "Open file location".
2. In HidHide's "Applications" tab, click "+" and pick that `.exe`, the same way as for SideStick
   ([above](#whitelisted)).
3. Close HidHide's window, then restart SimAppPro so it looks for its devices again.

**A panel's buttons through SideStick too** (a panel button driving something SimAppPro doesn't do): the same as a
stick, hidden and SimAppPro on the whitelist. Then give each button one job, in SideStick or in SimAppPro, never both.

**Panel screens gone blank, or SimAppPro says it can't find a device**, after hiding: SimAppPro isn't on the whitelist
yet. Add it as above, then restart SimAppPro.
