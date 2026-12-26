# Getting started

SkyCtl runs on a computer at the telescope: a **Raspberry Pi**, or an **x86-64 Linux computer** (a mini PC, a laptop, a virtual machine: see [A Linux computer](linux-computer.md)). You install it once, then control it from a phone or computer browser on the same network. The rest of this page is for Linux. There is also an **experimental** app for Windows 10 or 11, with no device ever tried on Windows and no promise of parity or testing: see [SkyCtl on Windows](windows.md). Apple silicon Macs have an **experimental** app too: [SkyCtl on macOS](macos.md).

## What you need

- A Raspberry Pi 4 or 5 with Raspberry Pi OS (64-bit, Bookworm or newer), **or** an x86-64 Linux computer with Debian 12 or Ubuntu 22.04 or newer, on your network.
- A supported camera and, optionally, a mount (see [Hardware](../reference/hardware.md)). You can try everything without hardware, see [below](#try-it-without-hardware).
- A phone, tablet or computer on the same Wi-Fi (or the Pi's own [hotspot](hotspot.md)).

## Install on the Pi

The full walkthrough, from a blank card, is the [Installation guide](install.md) (it also covers the signed apt repository, which makes updates one command). In short:

Download the package from the [latest release](https://github.com/skyctl-space/skyctl/releases/latest) and install it:

```sh
sudo apt install ./skyctl_*_$(dpkg --print-architecture).deb      # arm64 on a Pi, amd64 on a PC
```

That is the whole install: the package creates the service, starts it and enables it at boot. For a Pi that will run unattended at the telescope, follow [Setting up the Pi](pi-setup.md) once (about ten minutes) and finish with `skyctl-check`. To get updates through `apt` instead, set up the [apt repository](updating.md#with-the-signed-apt-repository).

## First connection from the phone

A box that was never set up opens a short [setup](first-run.md) first: its name, what you image and where you observe.

1. Join the same Wi-Fi as the Pi.
2. Open `http://<pi-name>.local/` in the browser (`<pi-name>` is the Pi's host name; the older `http://<pi-name>.local:8080/` works too).
3. Optional but recommended: set a password and add the page to the Home Screen. The first-run setup offers both; later see [Passwords, devices and who can do what](passwords-and-devices.md) and [Phone setup](phone-setup.md).

!!! warning
    By default there is no password and the server can move your mount. Keep it on a trusted network, or set a password.

The screen has the live view on top and six tabs along the bottom: **Camera, Focus, Aim, Track, Record, More**. They follow a session. The page does not scroll; the version you run is shown at the right of the status bar. Start with the [tour of the screen](screen.md).

## Before the first night

Do these once, at home (the site and the storage in [Settings](settings.md), the gear at the top right; the optical setup in the **More** tab, see [More](more.md)):

- **Site and clock** (Settings): the first-run setup asks for it. Later, type your latitude and longitude there, or use the location button on a secure address (see [Phone setup](phone-setup.md)).
- **Optical setup**: enter the telescope's focal length and any Barlow or reducer, and save it as a named setup if you use more than one telescope. Choose what you are imaging (the [profile](profiles.md), on the Camera tab).
- **Storage** (Settings): choose the USB drive for captures.

The first time the app opens it asks **what you want to do today** (just record a video, record and follow with a mount, many recordings and stacking, or everything) and starts the matching [guides](walkthrough.md): short tours that dim the screen and light up the control being explained, in order of complexity. The **?** in the header opens them again at any time, and words with a small **i** after them explain themselves; the [glossary](glossary.md) lists them all.

There is no checklist and no required order: connect a camera, a mount, your optical setup and your site in whatever order fits the session.

## What the service does by itself

The service starts at boot; there is nothing to launch. It reconnects the last camera and mount automatically, retrying for a couple of minutes while USB devices come up. Untick *Reconnect camera and mount at startup* (Settings > Advanced > Startup) to turn that off. Closing the camera or disconnecting the mount on purpose makes it forget them.

Before **Go to Sun**, fit the solar filter on the front of the telescope: see [Before you point at the Sun](aim.md#before-you-point-at-the-sun-fit-the-solar-filter).

It never switches on the mount's tracking by itself, because that moves the mount. After a restart, use **Go to Sun** or tick the tracking switch again (Aim tab; the rate buttons under it choose solar, lunar or star). Tracking targets and the guider calibration are not remembered between sessions.

## Try it without hardware

A simulated camera and mount are always listed. Open the simulated camera, connect the simulator mount, switch on solar tracking, start tracking, calibrate and centre. *Sim disc size* (under *Extra controls* on the Camera tab) above about 1.6 makes the disc overflow the frame like an H-alpha view. To make Optics agree with it, enter a focal length of 725 mm for a disc size of 3.

## Remove

`sudo apt remove skyctl` keeps your captures and the service account. `sudo apt purge skyctl` also removes the configuration files.

## Next

[The screen](screen.md), then the tabs in order: [Camera](camera.md), [Aim](aim.md), [Track](track.md), [Record](record.md).
