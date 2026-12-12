# Installation guide

From a blank memory card to the RustFlare screen on your phone, about twenty minutes. You do this once. Everything runs on a computer at the telescope, usually a **Raspberry Pi**; you control it from a phone, tablet or computer on the same network.

## Choose your path

| | **Path A: Raspberry Pi** | **Path B: mini PC (NUC), laptop or virtual machine** |
|---|---|---|
| Computer | Raspberry Pi 5 (or 4) | any x86-64 PC, Debian 12 or Ubuntu 22.04 or newer |
| System | Raspberry Pi OS (64-bit), written to a card | Debian or Ubuntu, installed the usual way |
| Package | `arm64` | `amd64` |
| Steps | 1, 2, 3, 4, 5, 6 | **1B**, 3, 4, 5B, 6 |
| Extras | the Pi's supply is monitored | battery, sleep and lid are handled ([details](linux-computer.md)) |

Both install the same program from the same apt repository, and the rest of the guide is shared. Where the paths differ, the step says so.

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
3. Install the extras you need (the program installs the rest itself, and ships ZWO's camera libraries): `sudo apt install avahi-daemon` for the `.local` name; `bluez` for a Bluetooth mount. The exact commands, and a firewall and `brltty` note, are in [A Linux computer](linux-computer.md#the-dependencies-by-apt).
4. A **laptop**: keep the adapter plugged in; RustFlare shows the battery and stops and saves a recording before it runs flat. A **virtual machine**: pass the camera's and the mount's USB devices through to it, and use bridged networking ([details](linux-computer.md#a-virtual-machine)).

## 3. Install RustFlare (both paths)

**From the signed apt repository (recommended: later updates are one command).** On the Pi or the Linux computer (the architecture, arm64 or amd64, is filled in for you):

```sh
curl -fsSL https://ddompe.github.io/rustflare/rustflare.gpg | sudo tee /usr/share/keyrings/rustflare.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/rustflare.gpg arch=$(dpkg --print-architecture)] https://ddompe.github.io/rustflare stable main" | sudo tee /etc/apt/sources.list.d/rustflare.list
sudo apt update && sudo apt install rustflare
```

**Or from a downloaded package** (for a Pi with no internet of its own, or to pick a version). Download the `.deb` and `SHA256SUMS` from the [releases page](https://github.com/ddompe/rustflare/releases/latest) on your computer, copy them to the Pi with `scp`, and on the Pi:

```sh
sha256sum -c SHA256SUMS --ignore-missing     # must print OK for the package
sudo apt install ./rustflare_*_$(dpkg --print-architecture).deb
```

(The release has a package for each architecture: the Pi's is `arm64`, a normal PC's is `amd64`; the command above picks yours.)

The package installs the recorder and the stacker as services that start by themselves at every boot, the camera and mount permissions, and the helper commands `rustflare-check`, `rustflare-tls`, `rustflare-hotspot`, `rustflare-user` and `rustflare-diag` (collects what we need to find a problem: [Sending us diagnostics](sending-diagnostics.md)). If you installed as a normal user, the services run as that user so they can write to the drives the desktop mounts for you.

Open `http://<host name>.local:8080/` in a browser on any device on the same network. You should see the live view. Without a camera, open the **Camera** tab and choose the *Simulated solar camera* to look around.

!!! warning
    Out of the box there is **no password** and the server can move a mount. Do the next step before you use it anywhere that is not your own network.

## 4. Secure it: HTTPS, and a password if you want one

On the Pi:

```sh
sudo rustflare-tls
sudo systemctl restart rustflare
```

This creates a small private certificate authority and a certificate for the Pi, and the service now also answers on `https://<host name>.local:8443`. Your phone must trust that authority once: the step by step for **iPhone and Android** is in [Phone setup](phone-setup.md), together with adding RustFlare to the Home Screen as an app. HTTPS is what makes the *Use this device's location* button, the Home Screen app and a password safe to use.

To set a password, see [Phone setup, Password](phone-setup.md#password).

## 5. The drive, the memory and a check (path A)

Follow [Setting up the Pi](pi-setup.md): the capture drive (the camera on a blue USB 3 port, a fast drive on the other blue port), the RAM buffer for your Pi's memory, and one reboot for the stacker's memory limit. Then:

```sh
rustflare-check
```

It changes nothing and prints OK, WARN or FAIL for each item, with what to do about a warning. Run it any time something seems off.

## 5B. The drive and a check (path B)

Plug in the recording drive (a USB 3 SSD is fine here; the Pi's USB 2 advice does not apply), select it in *More, Storage* and set the RAM buffer in *More, Advanced* (4 to 8 GB on a 16 GB machine). Then run `rustflare-check`, which prints OK, WARN or FAIL for each item. The Pi-specific lines (the supply) only appear where `vcgencmd` exists; a warning about a Pi-only setting can be ignored. More in [A Linux computer](linux-computer.md).

## 6. Connect the equipment and set up the site

1. Plug the camera into a **blue USB 3** port and the mount into the Pi (USB, or Bluetooth for a ZWO AM3).
2. In the app open the **Camera** tab and connect the camera, and the **Aim** tab and choose **Find my mount** (it asks each USB port which mount answers, read-only).
3. In **More** set your **Site** (latitude and longitude, or the location button once HTTPS works), your **Optical setup** (focal length, Barlow or reducer) and the **Storage** drive. [Getting started](getting-started.md#before-the-first-night) says what each does.

## Away from home

At a dark site with no Wi-Fi, use the Pi's own hotspot: [Field networking](hotspot.md). Set it up once at home.

## Updating, and when something is wrong

- On a computer with a small system partition and a big second one (a large `/home`, for example) the installer makes an empty `rustflare` folder on the second partition, owned by the account the recorder runs as, and says so on screen. Nothing is written into it until you choose it in More > Storage > Save to.
- Update with `sudo apt update && sudo apt install rustflare` (or the `apt install ./...deb` command with a newer package), with the Pi idle: [Updating](updating.md). Your settings and recordings stay.
- The address does not open: check `systemctl status rustflare` on the Pi, and see [Troubleshooting](troubleshooting.md). The log is `journalctl -u rustflare -e`.
- Remove it with `sudo apt remove rustflare`; `sudo apt purge rustflare` also deletes `/etc/default/rustflare` (the password and addresses you set there). Your settings, the certificate and what is in `/var/lib/rustflare`, and the recordings on your drive, are deliberately kept either way.
