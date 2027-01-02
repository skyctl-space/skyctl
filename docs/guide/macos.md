# SkyCtl on macOS

SkyCtl runs on Apple silicon Macs with macOS 15 or newer, as an app in the menu bar. It is made first for Linux (a Raspberry Pi and x86-64 computers), and some things of the Linux computer are left to macOS ([below](#devices)).

- **Intel Macs are not supported.**

## Install it

1. **Download** `SkyCtl-macOS_<version>_arm64.dmg` from the [releases page](https://github.com/skyctl-space/skyctl/releases). The macOS files are added after a release is published, once their build has passed its check.
2. **Open the disk image** and drag *SkyCtl* to *Applications*. An account that is not an administrator should use the *Applications* folder in its own home folder, or updates cannot replace the app.
3. **Open it.** The app is signed with a Developer ID and notarized by Apple, so it opens normally; macOS checks it with Apple the first time, which needs an internet connection. Downloaded a version before the first notarized release (it is named in its release notes)? Open *System Settings > Privacy & Security*, scroll to *Security* and choose *Open Anyway* beside SkyCtl, once.
4. **Answer the questions macOS asks** the first time they come up: access to files on a removable volume (to record to a USB drive or card), Bluetooth (a ZWO mount), and, if your firewall is on, incoming connections for `skyctl-server` (so that a phone can reach it). After an update macOS may ask again.

The page opens in SkyCtl's window. A phone or tablet on the same network opens `http://<the Mac's name>.local:8080` (the name is in *System Settings > General > Sharing*).

Closing the window does not stop SkyCtl: it stays in the menu bar. *Quit SkyCtl* stops it, and is refused while a recording, a run, a flip or a Go to is going on. *Start at login* is off unless you turn it on. *Quit* from the Dock closes the window's app and leaves the server running; open SkyCtl again to reach it.

**A lost password:** in Terminal run `/Applications/SkyCtl.app/Contents/MacOS/skyctl-server --reset-password` and type the code it prints under *Forgot the password?*.

**Where things are:** recordings in the `SkyCtl` folder of your Pictures (choose another folder or a drive in Settings); settings and logs in `~/Library/Application Support/app.skyctl.desktop` (*Open the logs folder* in the menu bar menu). If you delete or move the recordings folder while SkyCtl runs, it says so and makes it again, empty; a recording that was writing into it stops.

**Your location:** the app's window cannot read the Mac's location, so *Use this device's location* is greyed there: type the latitude and longitude.

## The Mac itself

- **Sleep.** SkyCtl asks macOS to stay awake while it records, tracks or guides. **A MacBook still sleeps when its lid is closed**, unless it is on power with an external display.
- **Power.** SkyCtl does not stop a recording on a low battery or power the Mac off.
- **Network, name, clock.** macOS manages them: SkyCtl does not set up Wi-Fi or a hotspot, rename the Mac or set its clock.
- **Drives.** macOS mounts them; *Settings > Storage > Eject drive* ejects one. Drives formatted NTFS can only be read.

## Devices

The makers' libraries are inside the app, and no maker driver has to be installed, except that some USB serial cables (Prolific, some CH34x) need their maker's driver. **Included** means the driver is built in; **Not supported** means it is not there. Which models each driver knows, and what was verified on Linux, is on the [Hardware](../reference/hardware.md) page. Serial ports are listed as `/dev/cu.*`.

| Device | On macOS |
|---|---|
| Simulated camera and mount | Included |
| ZWO ASI, Player One, ToupTek (and compatible), QHY and SVBONY cameras | Included, QHY's camera firmware too. Cooler, fan and anti-dew as on Linux |
| Webcams and other makers | Not supported |
| ZWO, Player One, ToupTek and QHY filter wheels | Included (a QHY CFW3 on its own cable over its serial port) |
| ZWO EAF focuser | Included, **macOS 27 or newer** (ZWO's library needs it; on an older Mac the Focuser panel says so) |
| Gemini focuser, QHY Q-Focuser | Included, over a serial port |
| ZWO CAA rotator | Included |
| Gemini flip-flat | Included, over a serial port |
| ZWO AM3 and AM5, iOptron (CEM70 series, HAE69C), OnStep, Sky-Watcher mounts over a USB serial cable | Included |
| Celestron through the hand control | Included, **no guiding**; it has never moved a real mount on any system |
| ZWO AM mounts over Bluetooth | Included; macOS asks for Bluetooth permission |
| ST4 guide cable | Not supported (as on Linux) |

## Features

| Feature | On macOS |
|---|---|
| Recording (SER, FITS) and stacking | Included |
| Sun, Moon and planet tracking and guiding, meridian flip, focus, calibration frames, cooler | Included: the same code as on Linux |
| The web page from a phone or tablet on the same network, password, pairing a phone | Included |
| Recording folder or drive, *Eject drive* | Included |
| Deep sky (experimental on Linux, off by default) | Included |
| The sky map, diagnostics, updates | Included (below) |
| Plate solving | Not supported |
| Wi-Fi and hotspot, computer name, clock and time zone | Not supported: use System Settings |
| Power off, stopping on a low battery | Not supported |
| Remote access (Tailscale) and the Secure address | Not supported |
| Writing recordings directly to the drive | Not supported |

## The sky map

The map's data is in the app. The colour sky picture (about 80 MB, for non-commercial use) is downloaded in *Settings > Sky*; the first-run setup offers it too.

## Updating

In a release made with the project's update key, **Settings > Updates** is the same page as on Linux and Windows: the version you run, what the new one changes, **Install**, **Go back** (needs internet: the app keeps no installer), **Stay on this version (pin)**, and your notes and "good" marks on each version from 1.0.0-beta5 on. SkyCtl copies your settings first, checks the signature of the download, replaces the app in place and starts it again; if the new version does not start within 4 minutes it asks whether to go back. This has not been tried on a real macOS install yet (simulators and tests only); for a version before 1.0.0-beta5, download its installer from the releases page and run it.

The menu bar menu has *Check for updates*. SkyCtl looks once a day and installs only when you say yes and nothing is running. If there is no such item, download the new disk image, quit SkyCtl and replace the app.

## When something does not work

Choose *Save diagnostics...* in the menu bar menu (it works even when the server does not start) and attach the zip to an issue at <https://github.com/skyctl-space/skyctl/issues>: say "macOS", the macOS version, and what went wrong. Your site, passwords, serial numbers, account and computer names are removed from it.

## Uninstall

Quit SkyCtl, then move it from *Applications* to the Bin. Your settings and recordings stay.
