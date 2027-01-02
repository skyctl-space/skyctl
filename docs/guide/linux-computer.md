# A Linux computer, a mini PC, a laptop or a virtual machine

SkyCtl runs on a Raspberry Pi, and equally on an **x86-64 Linux computer**: a mini PC (an Intel NUC or a similar small computer), an old laptop, or a virtual machine. They install from the same signed apt repository; the package for them is the **amd64** one. This page is what differs from a Pi. Everything else (the screen, the profiles, tracking, recording) is the same.

!!! note "Status"
    The amd64 package is built and installed in clean Debian and Ubuntu containers by the project's tests, which then run the end-to-end test on the simulators with the installed program. **Nothing with a camera, USB 3 or a mount has been tried on an x86 computer yet.** The first person to do so: please tell us how it went (the [hardware checklist](../project/hardware-checklist.md) says what to look at).

## Which systems

**Debian 12 or newer, Ubuntu 22.04 or newer** (and Raspberry Pi OS Bookworm or newer for a Pi): any Debian-family system with glibc 2.35 or later. The packages are for **amd64** (a normal PC) and **arm64** (a Pi and other 64-bit ARM boards). Another distribution (Fedora, Arch) has no package: build from source ([development guide](../project/development.md)).

A mini PC or a laptop is a stronger observatory computer than a Pi: real USB 3 ports, a fast internal drive, more memory. The RAM buffer is set in *Settings, Advanced* (the default is 1 GB, capped at 70 percent of the free memory); with 16 GB, 4 to 8 GB is comfortable.

## Install

On the computer (the architecture in the sources line is filled in for you):

```sh
curl -fsSL https://apt.skyctl.app/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://apt.skyctl.app stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

Then open `http://localhost:8080/` on the computer itself, or `http://<its name>.local/` from a phone on the same network (the package recommends `avahi-daemon`, which gives the `.local` name and lets SkyCtl announce itself; without it the computer still answers at its address). A manual run of `skyctl-server` as a normal user cannot bind port 80: it serves on 8080 alone and logs `port_fallback`. The Home Screen app and the password are in [Phone setup](phone-setup.md); the rest of the [installation guide](install.md) applies from step 3 on.

### The dependencies, by apt

The package installs what it needs: `libusb-1.0-0`, `libudev1`, `libstdc++6`, `python3`, `curl`, `ca-certificates`. **The camera and filter wheel libraries come with the package** (as packages of their own that `skyctl` depends on, one per maker: `skyctl-driver-zwo`, `-toupcam`, `-qhy`, `-playerone`; Player One's camera library is inside the program): ZWO's (cameras, EFW filter wheel, EAF focuser) are in `/opt/skyctl/lib/`, a private folder that is not in the system library path, and Player One's is next to the program. You install nothing for them, and a `libasi` from your distribution is not used (it is older: version 1.27 of December 2022 does not know the ASI462MM, which the bundled 1.42 does). What you may want to add:

```sh
sudo apt install avahi-daemon        # the <name>.local address (recommended by the package)
sudo apt install bluez               # a Bluetooth mount (the ZWO AM3 over Bluetooth)
```

QHY, ToupTek, Player One and ZWO libraries all come with it (the `skyctl-driver-*` packages, `/opt/skyctl/lib`); QHY cameras are supported but untested ([Hardware](../reference/hardware.md#qhy-cameras)). Only if the app says *the ZWO SDK is not installed* (a developer build without the bundled files, or a computer that is neither arm64 nor amd64) install `libasi` yourself (Debian *non-free*, Ubuntu *multiverse*; Raspberry Pi OS has it enabled): `sudo apt install libasi`, then `sudo systemctl restart skyctl`. To try another ZWO library on purpose, set `SKYCTL_ASI_LIB` (`SKYCTL_EFW_LIB`, `SKYCTL_EAF_LIB`) to its full path in `/etc/default/skyctl`: that is looked at before the bundled copy. The log and the camera self-test (`More > Send diagnostics`) say which file was loaded and its version (*ZWO SDK 1.42 loaded from /opt/skyctl/lib/libASICamera2.so (bundled with SkyCtl)*). ToupTek's library (`libtoupcam`) is not part of the package (ToupTek's SDK has no licence text that lets us pass it on): see [the ToupTek note](../reference/hardware.md#touptek-cameras-beta). The same holds for ToupTek cameras and filter wheels: ToupTek's `libtoupcam` is in the package too (acknowledged in More, *About*), and only a developer build or another CPU says *the ToupTek SDK is not installed*.

## What is different from a Pi

- **Core pinning.** On a Raspberry Pi with four cores the stacker is confined to cores 2 and 3 (the USB and SD-card interrupts are on core 0); on any other machine it is **not pinned**: the stacker already runs at the lowest priority with a CPU ceiling. The choice is a small file, `/etc/systemd/system/skyctl-stack.service.d/10-cpu-pinning.conf`, which the installer writes once, only on a Pi, and never overwrites; delete or edit it to change it, or copy `/usr/share/skyctl/10-cpu-pinning.conf.example` to pin on another machine (not worth it below four CPUs).
- **Power, battery and sleep.** *Settings, Power* appears on a machine that has a battery or can sleep. **A laptop's battery** is shown, with the time left, and a **safe stop** (on by default) stops and saves a recording at 5 percent (or 10 or 15) while it is discharging, so the file is not lost; it can also power the computer off afterwards. **Keep the computer awake** stops the computer sleeping, or closing the lid putting it to sleep, while a recording, tracking or guiding is busy (the default; or always, or never). A mini PC with no lid does not mention one, and a virtual machine, which has neither a battery nor a lid, shows nothing unless it can be suspended. Limits: it does not stop the power button, a battery that runs flat, or a desktop that darkens its own screen. See [Settings, Power](settings.md#power).
- **"Power off when done" powers off the computer.** It is the same switch as on a Pi (Record tab); here it is the whole computer.
- **The Pi tools** (`skyctl-memcg`, which edits the Pi's boot partition, and the Pi's under-voltage readings) do nothing on another machine: `skyctl-memcg` says so and leaves it alone, and a laptop's memory limits are enforced already. `skyctl-check` works everywhere and judges against what is configured.

## Things that commonly go wrong on a desktop Linux

These are reports about desktop systems in general, not yet seen with SkyCtl: look here if a device does not appear.

- **A serial device vanishes** (a mount's USB adapter, the Gemini focuser: a CH340 chip). Some desktops run **`brltty`** (a braille-display service), which claims that chip. If `ls /dev/ttyUSB*` shows nothing though `lsusb` lists the adapter, try `sudo apt remove brltty`. **ModemManager** can also probe serial ports for a while after plugging in.
- **The firewall.** Ubuntu desktops often run `ufw`: `sudo ufw allow 80/tcp` and `sudo ufw allow 8080/tcp` if the page does not open from the phone (check with `sudo ufw status`).
- **Suspend and the lid.** Use *Keep the computer awake* as above, or turn off automatic suspend in the desktop's power settings. Whether the recorder may take the lid-switch lock is decided by polkit: if the section says *logind refused the lock*, the [hardware checklist](../project/hardware-checklist.md) says what to add.
- **The drive.** A desktop mounts USB drives under your login (`/media/<you>/...`), which is why the installer runs the recorder as the person who installed it. Select the drive in *Settings, Storage*; eject it there before unplugging.

## A virtual machine

It works as far as the equipment can reach it: a virtual machine sees **no camera, mount or focuser until you pass the USB devices through** (VirtualBox and VMware: USB device filters, USB 3 passthrough is the weak point; KVM or libvirt: `hostdev` entries; WSL2: `usbipd-win`; Hyper-V and Docker Desktop on Windows: no direct USB passthrough). Use bridged networking so a phone can reach it, and note that the host may suspend, which stops everything. Without any equipment a virtual machine is a good way to try everything on the **simulators** (Camera tab: *Simulated solar camera*). None of the USB passthrough routes has been tested.

## Updating

`sudo apt update && sudo apt install skyctl`, with nothing recording. See [Updating](updating.md). From 1.0.0-beta5, **Settings > Updates** can install, go back and pin from the app (not yet tried on a real computer).
