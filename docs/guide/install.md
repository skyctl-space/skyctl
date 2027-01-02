# Installation guide

SkyCtl installs on four kinds of computer. Pick the one that will be at the telescope:

| Computer | How to install it |
|---|---|
| **Raspberry Pi** | This page, path A |
| **Linux computer** (x86-64: mini PC, laptop, virtual machine) | This page, path B |
| **Mac** (Apple silicon, macOS 15 or newer) | [SkyCtl on macOS](macos.md#install-it) |
| **Windows** 10 or 11, 64-bit (only two cameras and one mount on one PC tried) | [SkyCtl on Windows](windows.md#install-it). **First install your camera maker's Windows driver** ([links](windows.md#install-it)) |

**A ready system instead (beta).** Besides installing the package, a Raspberry Pi and an ASIAIR Plus can get **SkyCtl OS**: an image with SkyCtl already installed, on top of the plain Nightbase Linux. [SkyCtl Imager](https://skyctl.space/imager/) writes it from another computer onto the Pi's SD card or USB drive, or into the ASIAIR Plus, and reads it back to check it; **a card or drive for a Pi must be 32 GB or more** (the system takes 12 GB and your recordings and settings the rest), and SkyCtl Imager refuses a smaller one; its window walks you through every step. On the ASIAIR Plus built on a CM4 the case is opened once and a backup of the factory system is made first and kept in a library. The one built on an RK3568 is flash only: SkyCtl Imager makes no backup of it. Without a backup there is no way back to the factory system; a backup you made yourself can be imported and checked. It is a beta: the CM4 path has been tried on one unit, a Pi 5 and the RK3568 not yet. A command line alone does the same steps, for scripts and computers without a screen (on Windows it cannot write to a card or a box yet). SkyCtl is independent. All trademarks belong to their owners. Its code and releases: [skyctl-imager](https://github.com/skyctl-space/skyctl-imager), [skyctl-os](https://github.com/skyctl-space/skyctl-os), [nightbase](https://github.com/skyctl-space/nightbase).

The rest of this page is for Linux, which is what SkyCtl is made and tested on.

From a blank memory card to the SkyCtl screen on your phone, about twenty minutes. You do this once. Everything runs on a computer at the telescope, usually a **Raspberry Pi**; you control it from a phone, tablet or computer on the same network.

## Choose your path

| | **Path A: Raspberry Pi** | **Path B: mini PC (NUC), laptop or virtual machine** |
|---|---|---|
| Computer | Raspberry Pi 5 (or 4) | any x86-64 PC, Debian 12 or Ubuntu 22.04 or newer |
| System | Raspberry Pi OS (64-bit), written to a card | Debian or Ubuntu, installed the usual way |
| Package | `arm64` | `amd64` |
| Steps | 1, 2, 3, 4, 5, 6 | **1B**, 3, 4, 5B, 6 |
| Extras | the Pi's supply is monitored | battery, sleep and lid are handled ([details](linux-computer.md)) |

Both install the same program from the same apt repository, and the rest of the guide is shared. Where the paths differ, the step says so.

**SkyCtl OS** (the ready-to-use system image for an ASIAIR Plus CM4 or a Raspberry Pi, written with SkyCtl Imager) needs none of these steps. Its box answers at `http://<name>.local` (and still at `http://<name>.local:8080`); in the field, over its own hotspot, at `http://10.42.0.1`. The plain package installed as below also answers on port 80 when it can, and on 8080 always.

## What you need

- **Path A:** a **Raspberry Pi 5** (a Pi 4 works; 8 GB is best if you will stack) with the official 27 W power supply and a fan or active cooler.
- **Path B:** an **x86-64 computer** that stays on at the telescope (a NUC or similar mini PC, an old laptop, or a virtual machine), with Debian 12 or Ubuntu 22.04 or newer, a network connection and, for a laptop, its mains adapter.
- A **USB stick or SSD** for the recordings (on a Pi also a **microSD card**, 32 GB or more, for the system). On a Pi recordings do not belong on the SD card: see [Setting up the Pi](pi-setup.md#1-the-capture-drive).
- Path A: a computer to prepare the card (Windows, macOS or Linux), and your Wi-Fi name and password.
- A camera and, optionally, a mount ([Hardware](../reference/hardware.md)). You can try everything first on the built-in simulators with nothing connected.

## 1. Put Raspberry Pi OS on the card (path A)

1. Install **Raspberry Pi Imager** from [raspberrypi.com/software](https://www.raspberrypi.com/software/) on your computer.
2. Choose your Pi model, then the system **Raspberry Pi OS (64-bit)**, then the card.
3. When it offers *Edit settings* (or *Customisation*), fill in:
    - **Host name**: for example `astropi`. This becomes the address `astropi.local`, which you will type on your phone. Short and without spaces.
    - **User name and password**: your own. You need them for `ssh`.
    - **Wi-Fi**: your network's name and password, and your **Wi-Fi country** (the Pi will not use Wi-Fi without it).
    - **Services**: switch **SSH** on (password login is fine).
    - **Time zone**: yours.
4. Write the card, put it in the Pi and power it on. The first start takes a minute or two.

!!! tip
    If you would rather use a cable, plug the Pi into your router with Ethernet and skip the Wi-Fi settings.

## 2. Log in to the Pi (path A)

From your computer (on the same network), open a terminal (Windows: PowerShell) and run:

```sh
ssh <user>@<host name>.local
```

for example `ssh sam@astropi.local`. Accept the fingerprint question and type your password. If `astropi.local` is not found, find the Pi's address in your router's device list and use `ssh sam@192.168.1.50` with that number.

Bring the system up to date once (this takes a few minutes, and you do not do it again during an observing session):

```sh
sudo apt update && sudo apt full-upgrade -y
```

## 1B. Prepare the computer (path B)

1. Install **Debian 12 or newer, or Ubuntu 22.04 or newer** (a server install without a desktop is fine and lighter; a desktop is fine too). Give it a **host name** such as `astropi` (the address `astropi.local` on your phone), and set the **time zone**.
2. Make sure it is on your network, and bring it up to date once: `sudo apt update && sudo apt full-upgrade -y`. For remote login install `openssh-server` and use `ssh <user>@<host name>.local` as in step 2.
3. Install the extras you need (the program installs the rest itself, and ships the camera libraries of ZWO, Player One, ToupTek, QHY and SVBONY; QHY and SVBONY cameras are supported but untested): `sudo apt install avahi-daemon` for the `.local` name; `bluez` for a Bluetooth mount. The exact commands, and a firewall and `brltty` note, are in [A Linux computer](linux-computer.md#the-dependencies-by-apt).
4. A **laptop**: keep the adapter plugged in; SkyCtl shows the battery and stops and saves a recording before it runs flat. A **virtual machine**: pass the camera's and the mount's USB devices through to it, and use bridged networking ([details](linux-computer.md#a-virtual-machine)).

## 3. Install SkyCtl (both paths)

!!! note "Already running RustFlare?" <!-- rustflare-legacy -->
    Do not follow this page: [Coming from RustFlare](updating.md#coming-from-rustflare-024-or-older) says how to move your computer. <!-- rustflare-legacy -->

**From the signed apt repository (recommended: later updates are one command).** On the Pi or the Linux computer (the architecture, arm64 or amd64, is filled in for you):

```sh
curl -fsSL https://apt.skyctl.app/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://apt.skyctl.app stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

**Or from downloaded packages** (for a Pi with no internet of its own, or to pick a version). `skyctl` depends on packages of its own for the camera libraries and the colour sky pictures, so all of them go in one `apt install` command: [With a downloaded package](updating.md#with-a-downloaded-package) says which files to get.

The package installs the recorder and the stacker as services that start by themselves at every boot, the camera and mount permissions, and the helper commands `skyctl-check`, `skyctl-user` and `skyctl-diag` (collects what we need to find a problem: [Sending us diagnostics](sending-diagnostics.md)). If you installed as a normal user, the services run as that user so they can write to the drives the desktop mounts for you.

Open `http://<host name>.local/` in a browser on any device on the same network (`http://<host name>.local:8080/` answers too, and so does the address with the port in an old bookmark). You should see the live view. Without a camera, open the **Camera** tab and choose the *Simulated solar camera* to look around.

!!! warning
    Out of the computer there is **no password** and the server can move a mount. Do the next step before you use it anywhere that is not your own network.

## 4. A password, if you want one

The service answers on plain HTTP on port 80 and on port 8080 (the same page; the package lets it use port 80, and if another web server already holds port 80 it serves on 8080 alone and the log says `port_fallback`). It announces itself on the network (avahi, `_skyctl._tcp` and `_http._tcp`), so `http://<host name>.local` finds it; a Pi that still has the stock host name `raspberrypi` can be given a unique one (`skyctl-` and four characters of its id) when you agree to it in the setup; a host name you chose yourself is never changed. If `SKYCTL_BIND` is set, only that address is used (an upgrade comments out the old default line `SKYCTL_BIND=0.0.0.0:8080` of `/etc/default/skyctl`, once, so an older computer also answers on port 80; any other value you set is kept). Adding SkyCtl to the Home Screen of a phone is in [Phone setup](phone-setup.md); the beta apps for iPhone, iPad and Android are in [The remote control apps](remote-control-apps.md). The page is not a secure page, so a browser will not share a phone's location: type the latitude and longitude.

To set a password, see [Phone setup, Password](phone-setup.md#password). On a plain http page the password is not encrypted: use it on a network you trust.

## 5. The drive, the memory and a check (path A)

Follow [Setting up the Pi](pi-setup.md): the capture drive (the camera on a blue USB 3 port, a fast drive on the other blue port), the RAM buffer for your Pi's memory, and one reboot for the stacker's memory limit. Then:

```sh
skyctl-check
```

It changes nothing and prints OK, WARN or FAIL for each item, with what to do about a warning. Run it any time something seems off.

## 5B. The drive and a check (path B)

Plug in the recording drive (a USB 3 SSD is fine here; the Pi's USB 2 advice does not apply), select it in *Settings, Storage* and set the RAM buffer in *Settings, Advanced* (4 to 8 GB on a 16 GB machine). Then run `skyctl-check`, which prints OK, WARN or FAIL for each item. The Pi-specific lines (the supply) only appear where `vcgencmd` exists; a warning about a Pi-only setting can be ignored. More in [A Linux computer](linux-computer.md).

## 6. Connect the equipment and set up the site

1. Plug the camera into a **blue USB 3** port and the mount into the Pi (USB, or Bluetooth for a ZWO AM3).
2. In the app open the **Camera** tab and connect the camera, and the **Aim** tab and choose **Find my mount** (it asks each USB port which mount answers, read-only).
3. In **Settings** (the gear at the top right) set your **Site and clock** (type the latitude and longitude) and the **Storage** drive, and in **More** your **Optical setup** (focal length, Barlow or reducer). [Getting started](getting-started.md#before-the-first-night) says what each does.

## Away from home

At a dark site with no Wi-Fi, use the Pi's own hotspot: [Field networking](hotspot.md) (Settings, Wi-Fi). Set it up once at home.

## Updating, and when something is wrong

- Update with `sudo apt update && sudo apt install skyctl` (or, with [downloaded packages](updating.md#with-a-downloaded-package), newer ones), with the Pi idle: [Updating](updating.md). Your settings and recordings stay. From 1.0.0-beta5 the app also does this itself: **Settings > Updates** installs a newer version, goes back to an older one with your settings as they were, and can pin the version (tested on simulators only, not yet on a real Pi).
- The address does not open: check `systemctl status skyctl` on the Pi, and see [Troubleshooting](troubleshooting.md). The log is `journalctl -u skyctl -e`.
- Remove it with `sudo apt remove skyctl`; `sudo apt purge skyctl` also deletes `/etc/default/skyctl` (the password and addresses you set there). Your settings, what is in `/var/lib/skyctl`, and the recordings on your drive, are deliberately kept either way.
