# SkyCtl on macOS (experimental)

SkyCtl is made and tested on Linux (a Raspberry Pi and x86-64 computers). There is also an **experimental macOS app** for Apple silicon Macs with macOS 15 or newer. **No camera, mount or other device has been tried with it.** Do not rely on it for an event you cannot repeat.

## What to expect

- **No promise of parity or testing.** A feature of the Linux version may be missing, or present and broken, on a Mac. macOS is only improved as far as somebody takes it on ([why](../adr/0094-windows-is-experimental-and-never-costs-linux.md)).
- **What has been checked:** on an automatic macOS build machine, with no equipment, the installed app loads the makers' libraries, records and stacks on the simulated camera and stops cleanly.
- **Intel Macs are not supported.**

## Install it

1. **Download** `SkyCtl-macOS-experimental_<version>_arm64.dmg` from the [releases page](https://github.com/skyctl-space/skyctl/releases). The macOS files are added after a release is published, once their build has passed its check.
2. **Open the disk image** and drag *SkyCtl* to *Applications*. An account that is not an administrator should use the *Applications* folder in its own home folder, or updates cannot replace the app.
3. **Open it once.** The app is not notarized by Apple (there is no Apple developer account), so macOS refuses the first time. Open *System Settings > Privacy & Security*, scroll to *Security*, choose *Open Anyway* beside SkyCtl, and confirm. If macOS says the app is damaged instead, download it again.
4. **Answer the questions macOS asks** the first time they come up: access to files on a removable volume (to record to a USB drive or card), Bluetooth (a ZWO mount), and, if your firewall is on, incoming connections for `skyctl-server` (so that a phone can reach it). After an update macOS may ask again.

The page opens in SkyCtl's window. A phone or tablet on the same network opens `http://<the Mac's name>.local:8080` (the name is in *System Settings > General > Sharing*).

Closing the window does not stop SkyCtl: it stays in the menu bar. *Quit SkyCtl* stops it, and is refused while a recording, a run, a flip or a Go to is going on. *Start at login* is off unless you turn it on. *Quit* from the Dock closes the window's app and leaves the server running; open SkyCtl again to reach it.

**A lost password:** in Terminal run `/Applications/SkyCtl.app/Contents/MacOS/skyctl-server --reset-password` and type the code it prints under *Forgot the password?*.

**Where things are:** recordings in the `SkyCtl` folder of your Pictures (choose another folder or a drive in Settings); settings and logs in `~/Library/Application Support/app.skyctl.desktop` (*Open the logs folder* in the menu bar menu).

## The Mac itself

- **Sleep.** SkyCtl asks macOS to stay awake while it records, tracks or guides. **A MacBook still sleeps when its lid is closed**, unless it is on power with an external display.
- **Power.** SkyCtl does not stop a recording on a low battery or power the Mac off.
- **Network, name, clock.** macOS manages them: SkyCtl does not set up Wi-Fi or a hotspot, rename the Mac or set its clock.
- **Drives.** macOS mounts them; *Settings > Storage > Eject drive* ejects one. Drives formatted NTFS can only be read.

## Devices

The makers' libraries are inside the app, and no maker driver has to be installed, except that some USB serial cables (Prolific, some CH34x) need their maker's driver.

| Device | On macOS |
|---|---|
| ZWO, Player One, ToupTek, QHY and SVBONY cameras | Experimental |
| ZWO and Player One filter wheels, ZWO rotator | Experimental |
| ZWO EAF focuser | Experimental, **macOS 27 or newer** (ZWO's library needs it) |
| Mounts over a USB serial cable | Experimental |
| ZWO AM mounts over Bluetooth | Experimental |
| Serial accessories (Gemini focuser and flip-flat, QHY Q-Focuser and CFW3) | Experimental |

Not on macOS: the plate solver, Wi-Fi and hotspot, remote access, the Secure address, powering off, direct writes to the drive.

## The sky map

The map's data is in the app. The colour sky picture (about 80 MB, for non-commercial use) is downloaded in *Settings > Sky*.

## Updating

If the release was made with the project's update key, the menu bar menu has *Check for updates*. SkyCtl looks once a day and installs only when you say yes and nothing is running. If there is no such item, download the new disk image, quit SkyCtl and replace the app.

## When something does not work

Choose *Save diagnostics...* in the menu bar menu (it works even when the server does not start) and attach the zip to an issue at <https://github.com/skyctl-space/skyctl/issues>: say "macOS", the macOS version, and what went wrong. Your site, passwords, serial numbers, account and computer names are removed from it.

## Uninstall

Quit SkyCtl, then move it from *Applications* to the Bin. Your settings and recordings stay.
