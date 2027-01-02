# Troubleshooting and FAQ

The status bar at the bottom of the screen shows the last problem (tap it to read all of it, *Dismiss* removes it). Find it below.

The fixes below are for Linux (a Pi or a computer). For the desktop apps, start with [On Windows](#on-windows) or [On macOS](#on-macos).

## Camera

### The camera is not found

- Still stuck, or the app crashes with a camera: open Settings, Help and records, Send diagnostics, make the file and email it to us ([Sending us what we need](sending-diagnostics.md)).
- Check the USB cable and port, then look at the camera list in the Camera tab. A Player One or ZWO ASI camera appears by its name.
- ZWO's libraries (ASI cameras, EFW filter wheel, EAF focuser, CAA rotator) ship in the package `skyctl-driver-zwo` (which `skyctl` depends on), in `/opt/skyctl/lib/`: there is nothing to install. If the status bar says *a ZWO camera is plugged in, but the ZWO SDK is not installed* the bundled file is missing (a developer build, a computer that is not arm64 or amd64, or a file deleted): reinstall the package (`sudo apt install --reinstall skyctl-driver-zwo`), or install `libasi` (Debian *non-free*, Ubuntu *multiverse*, already on in Raspberry Pi OS) or point `SKYCTL_ASI_LIB` at ZWO's library. Player One's filter wheel library (`libPlayerOnePW.so`) ships there too: if the status bar says *Player One filter wheel found: its SDK is not installed*, reinstall the package, or copy `libPlayerOnePW.so` from Player One's filter wheel SDK to `/usr/local/lib` (and run `sudo ldconfig`), or set `SKYCTL_PLAYERONE_WHEEL_LIB` to it. A ZWO filter wheel gives *ZWO filter wheel found: its SDK is not installed*; the diagnostics file says "a ZWO device is plugged in but the ZWO SDK is not installed".
- A ZWO SDK that "could not be loaded" is not the same as one that is missing: the message lists what the system said for every file name tried (wrong architecture, a library it needs that is not installed such as `libusb-1.0-0`). A camera that is on the USB bus but not listed, with an SDK that loaded, means an SDK too old for that model: the bundled 1.42 knows the ASI462MM, an older one named by `SKYCTL_ASI_LIB` (or the distribution's 1.27 when the bundled file is absent) does not. The camera self-test in the diagnostics file (`skyctl-diag`) says which SDK version was loaded, and from where.
- ToupTek cameras and filter wheels use ToupTek's `libtoupcam`, which the package `skyctl-driver-toupcam` ships in `/opt/skyctl/lib` (SDK 60.33015.20261024; ToupTek is acknowledged in Settings, *Help and records*). If the app says the ToupTek SDK is not installed, this package has no copy for your computer (a developer build, or a CPU that is neither arm64 nor amd64): reinstall the package, or install INDI's `libtoupcam` package, or set `SKYCTL_TOUPCAM_LIB` to the `libtoupcam.so` of ToupTek's SDK (`linux/x64`, or `linux/arm64/glibc` on a Pi).
- A **QHY CFW3 filter wheel in USB mode** or a **QHY Q-Focuser** that is not listed (both **supported but untested**): the app offers a serial port when its `/dev/serial/by-id` name has `qhy` in it or its USB vendor id is `1618`; their real USB ids and serial speed are not known. Name the port yourself in the service's environment (`sudo systemctl edit skyctl`, then `Environment=SKYCTL_QHY_CFW3_PORT=/dev/ttyACM0` or `SKYCTL_QHY_FOCUSER_PORT=...`, and `..._BAUD=` or `..._USB_IDS=1a86:7523` if needed), restart, and tell us what `lsusb` and `ls -l /dev/serial/by-id` show: [Hardware](../reference/hardware.md#filter-wheels). A QHY wheel on a QHY camera's own port appears only while that camera is open.
- QHY cameras are **supported but untested**: nobody on the project has had one yet, so the first real report decides. QHY's library and its camera firmware ship in the package `skyctl-driver-qhy`, in `/opt/skyctl/lib`; a blank QHY camera (USB vendor `1618` in `lsusb`) first has its firmware uploaded by the app (the log says *QHY: uploading firmware*; the camera appears in the list a few seconds later). If it does not appear, or the status bar says *QHY camera found: its SDK is not installed*, follow [Hardware, QHY cameras](../reference/hardware.md#qhy-cameras) (the udev and `fxload` route for a model where the upload does not work) and open an issue with the output of `skyctl-server --diag-cameras` (stop the app first: `sudo systemctl stop skyctl`). Never run the `install.sh` of QHY's SDK: it replaces the system's `fxload`.
- A Player One SDK error that used to stop the whole app (after the camera dropped off the bus) now shows as a camera error beginning "Player One SDK:"; the app treats it as a dropped camera and reconnects.
- The simulated camera is always there. If only that appears, the real camera is not visible to the computer (`lsusb` shows whether it is; in a virtual machine the USB device must be passed through).
- A serial device (a mount's adapter, the Gemini focuser) that appears in `lsusb` but not in `/dev/ttyUSB*` on a desktop Linux: `brltty` may be claiming it (`sudo apt remove brltty`). See [A Linux computer](linux-computer.md#things-that-commonly-go-wrong-on-a-desktop-linux).

### An SVBONY camera is not listed

SVBONY support is experimental: it has never run on a real camera. It covers the SV305 and later, not the SV105 or SV205 webcams. On Linux the library comes in `skyctl-driver-svbony`; check that the package is installed, then run `skyctl-server --diag-cameras` with the app stopped and send us the output.

### The frame rate is low

A USB 3 camera on a USB 2 port or cable runs at a fraction of its speed (about 9 to 17 fps instead of 50 or more). Use a blue (USB 3) port and a USB 3 cable. Put the USB stick on a different blue port than the camera so they do not share a controller.

## Mount

### Mount Bluetooth does not connect

Close the ZWO phone app first (the mount accepts only one connection), press the mount's pairing button, then use *Scan for mounts* again. If the link drops, press the pairing button again. A USB mount is found again automatically.

### The mount is not found or does not answer (USB)

Press **Find my mount** on the Aim tab: it asks every serial port which mount answers. If none does, switch the mount on, check the cable (an iOptron mount needs its USB-to-serial adapter plugged into the mount's own port) and choose the driver by hand. The iOptron HAE69C answers some commands (tracking, stop) only after 300 to 600 ms; SkyCtl waits up to 2 seconds for each reply. `GET /api/debug/mount` lists every command and reply.

### A Celestron mount: Go to is refused, or there is no guiding

Celestron support is experimental and has never moved a real mount. Connect to the **hand control**, not the mount's AUX port, and close other telescope programs. Go to and Sync are refused until the mount is **aligned on the hand control**. Calibrate and guiding are greyed on purpose: there is no guiding ([Hardware](../reference/hardware.md#celestron-mounts)).

### The mount's clock or place differs

The notes chip on the picture says so (*Clock off 3 min*). The iOptron HAE69C has no clock battery and starts from 2017-01-01 14:00 UTC each time it is switched on. Open **Mount time and place** on the Aim tab and press *Send site and time to the mount*, or leave *Send them by themselves when connecting* on. It needs a saved site and a synchronised Pi clock.

### Go to Sun refuses

Set your site (Settings > Site and clock), check that the Sun is above the horizon, and check the clock (below). It also refuses while a recording is running.

### Tracking is off after a restart

On purpose: SkyCtl never switches the mount's tracking on by itself. Use Go to Sun (or Go to a planet or the Moon) or tick the tracking switch on the Aim tab; it keeps the rate you last used (solar, lunar or star).

If SkyCtl restarted while a Go to was running, it sends the mount nothing: the move finishes by itself, and the tracking rate for the new target is **not** set (the mount keeps the rate it had). A warning says so. Check the rate on the Aim tab, or do the Go to again.

## Focuser

### The focuser is not found, or does not come back after a power loss

A ZWO EAF is found by itself when it is plugged in; the Focus tab says *No focuser is connected* with a **Find a focuser** button. The EAF hangs from the camera's USB hub: when the camera loses its power (a battery that runs out) the focuser goes with it, and both are reconnected by themselves when the power returns (the app looks every 20 seconds). If it is still missing, check that the USB cable is in and that the package's udev rule is installed (`lsusb` should show `ZWO EFF`, ID `03c3:1f10`, and `/dev/hidraw*` should be readable by the `skyctl` user); then press **Rescan** on the Focus tab and **Connect focuser**.

If the status bar says *ZWO focuser found: no kernel driver holds it*, the EAF is on the USB bus but the kernel's HID driver let go of it, so there is no `/dev/hidraw*` for it and ZWO's library cannot see it (the same goes for a ZWO filter wheel or rotator). Unplug it and plug it in again, or give it back without unplugging with the command the message shows (`echo <interface> | sudo tee /sys/bus/usb/drivers/usbhid/bind`), then press **Rescan**. If it happens again, keep the output of `sudo dmesg | grep -i -E 'usbhid|hid-generic|hidraw'` (or a `sudo skyctl-diag` bundle, which records the driver of every interface) for a bug report: what lets go of it is not known yet. *SkyCtl may not open it* means the `/dev/hidraw*` node is not readable and writable by the `skyctl` user (it should be `root plugdev`, `crw-rw-r--`).

### Autofocus ends with "No clear peak" or "at the end of the sweep"

"No clear peak" means the score hardly changed over the sweep: the target is not in view, the cap is on, the exposure clips or is too dark, or the sweep is far from focus. "The sharpest point was at the end of the sweep" means the true focus is further that way: the focuser has gone back to where it started: run Find focus again from where you think focus is, or set a wider range under Setup > Autofocus. Autofocus does not run while a recording runs, and it stops if the camera closes.

## Tracking

- *No Sun found*: too dark (raise the exposure) or no limb in view. Use the **Feature** tracker on a sunspot or plage.
- *Target lost*: the tracker keeps retrying; guiding pauses until it recovers.
- The Sun's measured size disagrees with the optical setup (More > Optical setup): check the focal length and Barlow factor, then use *Use measured*.

### The Sun jumps, or tracking is lost in shadows and cloud

Brief losses (under 2 seconds) are ignored. Longer ones show in the status bar; guiding goes on from the measured drift if it can, and resumes by itself. If the Sun really moved a long way and came back, read the mount log: see [Debugging and logs](../reference/debugging.md#reading-them).

### Guiding stopped: "the error kept growing after the corrections"

Since 0.26 one such event is not a stop: the guider pauses 15 s and resumes with weaker corrections (event `guiding_backoff`, see [Track](track.md)); it stops, with this message, at the third within 10 minutes.

The guider noticed that the corrections made the offset larger: three judgements in a row each larger than the one before, or (the faster rule, for recordings that are judged once per burst) a steady growth of more than 25 px over two or more corrections within 90 seconds, with the target not moved in between. So the mount is not moving the way the calibration says. The usual causes are a meridian flip (the picture turns over by about 180 degrees: calibrate again), a calibration restored from the other side of the pier (the app turns a saved calibration over, or refuses it, but cannot know about a flip done by hand while it was off), or a calibration made on a bad measurement (cloud, a shadow). Press **Calibrate**, then **Start guiding** again. Seeing and ordinary drift never trigger this.

### The mount stopped tracking past the meridian

The AM3 stops tracking at its own limit past the meridian (about 19 minutes on 2026-11-22 with the flip off). Flip before then: [Meridian flip](aim.md#meridian-flip). A *Go to Sun* sent afterwards makes the mount turn over, and the Sun then has to be centred by hand.

## Recording and storage

- *Storage not available*: the drive is not mounted. Reconnect it or choose another in Settings > Storage.
- **Disk full**: recording stops cleanly below 50 MB free, keeping the frames, and will not start below 200 MB. Free up space or pick another drive.
- **The drive cannot be written**: after `sudo apt install` the service runs as the installing user. If another user owns the drive, run `sudo skyctl-user <your-login>`.
- **The recording stops at 4 GB**: not a stop. FAT32 sticks cannot hold bigger files, so the recording continues in `_part2`, `_part3` files. exFAT or ext4 avoids the split (SkyCtl never formats a drive).
- **Mostly dark** in the file manager (Files): the cap was on or the Sun was out of view.

## Stacking from memory

**It says "bursts are recorded as video and not stacked from memory".** The stacker was not running or not connected, a burst was too big for the RAM buffer, or a stack could not finish in time. The message in the status bar gives the reason; nothing was lost. Check `systemctl status skyctl-stack`, and Settings > Advanced > RAM buffer.

**A colour burst fell back to video.** The stacker stacks colour recordings ([Stacking](stacking.md#colour-cameras)) since 0.21; before that every colour burst was written as video. If a colour burst still falls back to video, read the message: a colour stack takes about twice the time of a mono one, so "it would not be finished before the next burst overwrote it" is likelier with a big colour frame; use fewer frames per burst or a smaller region of interest.

**"Stack only" is refused.** It needs the stacker, and there is no stacker connected: `sudo systemctl start skyctl-stack`.

**A stack was made but I wanted the video.** Choose *Keep video* or *Video + stack* before recording. A burst that was not written cannot be recovered.

## Clock and site

The Pi computes where the Sun is from its clock and your site. Without a network the clock may be wrong, and Go to Sun then points the wrong way. Settings > Site and clock shows whether the clock is synchronised. A Pi with no network and no battery-backed clock needs a network connection at least once to set it.

## The page will not load

- Use `http://<pi-name>.local` (or `http://<pi-name>.local:8080`), or the Pi's IP address if `.local` names do not work on your network. If two Pis answer to the same name (both are `raspberrypi`), only one is found: give each a name of its own (SkyCtl offers `skyctl-` and four characters of its id in the setup).
- `https://<pi-name>.local:8443` (the setup of old versions, with a certificate you installed) does not answer any more. The two `https://` addresses that do exist are the [Secure address](secure-address.md) (a name ending in `skyctl.link`) and the [Tailscale address](remote-access.md); each works only after it was turned on in Settings.
- On the Pi: `systemctl status skyctl` and `journalctl -u skyctl -f` show the service and its log.

## I forgot the password

There is no email reset: you need to be next to the computer. On the sign-in sheet choose **Forgot the password?** for the two ways (a command on the computer, or an empty file named `skyctl-reset` in the card's boot folder). See [Passwords, devices and who can do what](passwords-and-devices.md#if-you-forget-the-password).

## The page says the address is not allowed (421)

Once the computer has a password it answers only the names it knows: its host name, its `.local` name, `localhost` and any IP address. A name that points at the computer from your router or a DNS entry is refused with a 421. Reach the computer by its `.local` name or its IP address, or add the name to `SKYCTL_ALLOWED_HOSTS` in `/etc/default/skyctl` (a comma-separated list) and restart the service.

## Location button does nothing

This page is not a secure page, so the browser will not share this device's location, and SkyCtl does not offer the button (Aim's *Set your site first* and Settings > Site and clock say so and make **Type it in** the main action). Type the latitude and longitude, or open the computer on its [Secure address](secure-address.md) or its [Tailscale address](remote-access.md): both are secure pages and the button works there. The first-run setup has its own way round it (a small page of the project asks the phone and brings the numbers back).

## The camera or the drive keeps dropping off

Signs: "camera error" now and then, a recording that stops, guiding that stops by itself, `usb 2-1: USB disconnect` in `journalctl -k`, a drive that comes back read-only. SkyCtl says nothing in advance about how the ports are used; it reports trouble it has **seen**: *USB trouble: the camera dropped 2 times in the last hour* (or the capture drive was lost), with what was seen, the link speeds it knows and one suggestion (tap the bar). What is known on the Raspberry Pi 5: a USB 3 camera and a USB 3 drive sharing **one** controller dropped off the bus under load (issue #105); the two blue ports are on **different** controllers (`lsusb -t` shows buses 2 and 4), and with the camera on one and the drive on the other a 5 hour run of bursts at 75 MB/s had no trouble; a drive on the black USB 2.0 ports writes only about 28 MB/s, too slow for big bursts. Other drives may behave differently. Next, power: `vcgencmd get_throttled` should say `0x0` and `journalctl -k | grep -i undervolt` should be empty; a weak supply or a long thin cable causes the same symptoms.

What the app does when the camera drops: it stops the recording, says so in a notice that stays (with what it stopped), reconnects the camera by itself, and when the picture is back it starts **tracking and guiding** again (held where they were; within ten minutes of the drop). A sequence that was recording is started again by itself (the next burst, the numbers carry on, a countdown with Cancel; [Record](record.md#a-sequence-that-carries-on-by-itself)). Pressing Stop tracking or Stop guiding meanwhile cancels the automatic restart.

### The camera opens but sends no picture

After three openings in a row that never gave a single picture, SkyCtl stops reconnecting the camera, leaves it closed and says so once, in a notice and in the status bar (red: *Camera sends no picture: not reconnected*; tap it for the last error). Before this it reopened the camera over and over and the page flickered each time. A camera that gives pictures between its drops is still reconnected as before.

Likely causes: the USB link, cable, port or hub (`dmesg` or `journalctl -k` shows `USB disconnect` lines), and on Linux a limit on the memory USB may use: frames over 8 MiB need `usbfs_memory_mb` raised above its default of 16 (the package's udev rule does it). Fix it, then open the camera again in the Camera tab: that starts the count afresh. A sequence that was waiting for the camera is not started again in that case (a notice says so); start it again by hand once the picture is back.

### Raspberry Pi 5: the USB current limit

Signs: the camera (or the capture drive) disconnects and comes back under load, sometimes every few minutes, while the Pi's input voltage looks normal; `usb usbN-portM: over-current change` lines in `journalctl -k` or `dmesg` (all ports at once means the Pi cut their power); `clear halt failed` from libusb; the camera dropping with a short cable and a good port.

Why: a Raspberry Pi 5 gives its USB ports **600 mA in total** unless it knows that the power supply can deliver 5 A. With a supply it does not recognise as 5 V / 5 A (many good adapters that deliver 5 A are not recognised), the limit stays at 600 mA, and a camera plus a bus-powered drive can ask for more. **Settings > Power** says *USB current limit: default* or *lifted*, and the diagnostics file (**Settings > Help and records > Send diagnostics**) records it with the supply's input voltage and any over-current lines.

What to do, in this order:

1. **Check the supply.** The official Raspberry Pi 27 W supply, or an adapter that really delivers **5 V at 5 A** (read the label and the maker's data sheet, not only the connector). A phone charger, a 3 A supply or a long thin cable is not enough.
2. **A powered USB 3 hub** for the camera or the drive is the safe fix whatever the supply: they draw their power from the hub and not from the Pi.
3. **Only if the supply is verified,** the Pi can be told to allow its ports the full 1.6 A: add `usb_max_current_enable=1` under `[all]` in `/boot/firmware/config.txt` (keep a copy of the file first) and reboot. `vcgencmd get_config usb_max_current_enable` then says `1`.

**Do not lift the limit without verifying the supply.** With a supply that cannot deliver 5 A at 5 V the ports can then draw more than the supply gives: the Pi browns out under load (under-voltage, resets, a camera that disappears, a drive that comes back read-only or corrupted, a damaged SD card), and a cheap adapter can overheat. If you are not sure, leave it at the default and use a powered hub. After changing it, watch the input voltage in Settings > Power during a long recording: it should stay above about 4.9 V, with no *under-voltage* and `vcgencmd get_throttled` at `0x0`.

On the maintainer's Pi 5, a 5.1 V / 5 A adapter with `usb_max_current_enable=1` ended camera drops that had happened every 2 to 23 minutes (an hour and more without one afterwards); it is one rig, so treat it as an example and not as a guarantee.

### A small x86 computer, a laptop or a virtual machine: the camera is not found, or drops off

Check these first (Settings > Help and records > Send diagnostics collects them for you; `usb.txt` and `system.txt`):

1. **Is the camera on the bus at all?** `lsusb` (package `usbutils`, installed with SkyCtl) lists it: a ZWO camera as `03c3:`, a Player One as `a0a0:`. Not listed: another cable, another port (a USB 3 port directly on the computer, not a hub or a front-panel extension), and for a virtual machine pass the USB device through to it.
2. **At USB 3 speed?** `lsusb -t` should say `5000M` for a USB 3 camera. `480M` means it fell back to USB 2 (cable, port or hub).
3. **USB autosuspend.** Many Linux computers let the kernel switch idle USB devices off to save power, and a camera that is powered down drops off the bus. `system.txt` lists `usbcore.autosuspend` (`-1` is off; the default is 2 seconds) and, for each device, `control=on` (never suspended) or `control=auto`. For one camera: `echo on | sudo tee /sys/bus/usb/devices/<id>/power/control`, where `<id>` is the device's name in that list (for example `1-2`). For all devices, after a backup of `/etc/default/grub`, add `usbcore.autosuspend=-1` to `GRUB_CMDLINE_LINUX_DEFAULT`, run `sudo update-grub` and reboot: it affects every USB device of the computer, and is the usual fix for a camera that disappears after a few minutes of idle.
4. **The controller.** `system.txt` names the USB controller chip. Some controllers or hubs misbehave under a camera's full speed: another port (they are often on different controllers), or a powered USB 3 hub, are the things to try. A BIOS option called *USB power saving* or *ErP* can switch ports off too.
5. **A laptop on battery** may limit USB power: try it on mains.

The kernel's `dmesg.txt` shows a camera that resets (`USB disconnect`, then `new SuperSpeed USB device` a second later) and any `xhci` messages.

## The drive was pulled without ejecting

Pulling the USB drive during a recording stops the recording cleanly and keeps what was already written (the SER header is updated every 50 frames, so the file opens; `scripts/ser-repair.py` repairs a file that was cut earlier). The frames still in memory are lost, and the app says so until you dismiss it. Afterwards Settings > Storage names the problem in words:

- **"was unplugged without being ejected"**: the mount is left over from the removed drive. Plug the drive in again; if it appears under a new name the app finds it by its label, otherwise choose it in Settings > Storage.
- **"is mounted read-only: the filesystem has errors"**: the kernel found errors in the drive's filesystem, which is what a pulled drive comes back as. Nothing can be recorded to it until it is checked: unmount it and run `sudo fsck.vfat -a /dev/sdX1` on the Pi (the message gives the device), then plug it in again.

Use **Eject drive** (Settings > Storage) to avoid all of this.

## On Windows

With the Windows app only two cameras and one mount on one PC have been tried with it ([what is supported](windows.md)).

- **Windows warns about an unknown publisher:** the installer is not signed ([Install it](windows.md#install-it)).
- **A camera is not listed:** install the maker's Windows camera driver from the maker's website, then plug the camera in again.
- **A ZWO filter wheel or rotator, or an SVBONY camera, is not listed** and the status bar says a library would not load: install the [Microsoft runtime](windows.md#the-microsoft-runtimes) it names, then quit and start SkyCtl again.
- **A mount or serial accessory is not found:** check that Windows shows a `COM` port for it (Device Manager; the cable may need its maker's driver) and that no other program holds the port. Bluetooth mounts are not supported.
- **A phone cannot open the page:** allow `skyctl-server` on **private** networks (not public) in Windows Firewall, check that Windows has your Wi-Fi marked as *Private*, and use `http://<the computer's address>:8080`.
- **SkyCtl is still running after closing the window:** that is meant. Quit it from the tray icon.
- **Reporting it:** choose *Save diagnostics...* in the tray menu and attach the zip to an issue ([diagnostics](windows.md#when-something-does-not-work-save-diagnostics), [what to say](windows.md#telling-us-what-happened)).

## On macOS

The macOS app is described in [SkyCtl on macOS](macos.md).

- **macOS refuses to open the app:** a download from the first notarized release on opens normally (macOS needs the internet once to check it). An older download is not notarized: use *Open Anyway* ([Install it](macos.md#install-it)).
- **A camera is not listed:** no maker driver is needed. Unplug it and plug it in again, then restart SkyCtl.
- **The ZWO EAF focuser is greyed:** it needs macOS 27 or newer.
- **A mount or serial accessory is not found:** some USB serial cables need their maker's driver, and no other program may hold the port.
- **A ZWO mount over Bluetooth is not found:** allow SkyCtl under *System Settings > Privacy & Security > Bluetooth*, close the ZWO phone app and press the mount's pairing button.
- **A phone cannot open the page:** if the macOS firewall is on, allow incoming connections for `skyctl-server`; use `http://<the Mac's name>.local:8080`.
- **SkyCtl is still running after closing the window:** that is meant. Quit it from the menu bar icon.
- **Reporting it:** choose *Save diagnostics...* in the menu bar menu and attach the zip to an issue.
