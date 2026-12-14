# Setting up the Pi

!!! note "Not a Pi?"
    This page is for a Raspberry Pi. For a mini PC, a laptop or a virtual machine see [A Linux computer](linux-computer.md).

RustFlare installs with one command, but a Pi that records for hours next to a stacker is worth ten minutes of setup. Everything below was done and checked on a Raspberry Pi 5 (8 GB, Raspberry Pi OS based on Debian 13) with a USB stick as the capture drive. When you are done, run:

```sh
rustflare-check
```

It changes nothing; it prints OK, WARN or FAIL for each item below and tells you what to do about a warning.

## 1. The capture drive

- **Use a drive, not the SD card.** Select it in Settings > Storage. RustFlare remembers the drive by its filesystem **UUID** and the folder on it, so it finds the drive again however the desktop names the mount (`LABEL`, then `LABEL1` after a replug). You never need to reselect it.
- **Filesystem.** FAT32 (most factory-formatted sticks) works: RustFlare splits a recording into `_part2`, `_part3` files before 4 GB. exFAT or ext4 avoids the splitting; format a drive with the same label if you want one.
- **Speed matters more than size.** The stick tested here wrote about 70 MB/s and paused for up to 1.2 s a few times a minute even with nothing else running. The RAM buffer (section 2) hides those pauses from the camera; a faster stick or an SSD makes them rarer. The Apollo-M Mini at full rate produces about 325 MB/s, far more than any stick takes, so a buffer fills during a long burst whatever you use (see *Keep camera speed* under Record > Advanced).
- **Which port: the camera on a blue USB 3 port; the drive on the other blue port if it is fast, on a black USB 2.0 port only for light use.** The two blue ports are on different USB controllers (`lsusb -t` shows buses 2 and 4). On the Raspberry Pi 5 a USB 3 camera and a USB 3 drive sharing one controller dropped off the bus under load (issue #105); with the camera on one blue port and the drive on the other, 5 hours of bursts ran with no USB trouble and the drive wrote 75 MB/s. A black USB 2.0 port writes about 28 MB/s, which cannot keep up with bursts of 300 frames every 40 s, though it is enough for the stack-only and best-frames modes. RustFlare does not warn about the arrangement in advance; the *Saving to* line shows the drive's link speed, and if trouble is actually seen (the camera or the drive dropping) the status bar says so. If the cause turns out to be power rather than the port, a powered USB hub or a 27 W supply with `usb_max_current_enable=1` are the things to try (not established). For long full-rate recordings the stick is the limit anyway (60 to 100 MB/s): see [recording to the SD card](record.md#recording-to-the-pis-own-sd-card).
- **Eject before you unplug** (Settings > Storage), so the stick is flushed. A pulled stick leaves a recording that can be repaired with `scripts/ser-repair.py`.
- **A fixed mount point is optional.** If you want `/mnt/astrodrive` always, add `UUID=<your uuid> /mnt/astrodrive vfat nofail,x-systemd.automount,uid=<your login>,gid=<your login> 0 0` to `/etc/fstab` (the UUID is in `rustflare-check`'s output and in `lsblk -f`) and select that folder once. Not needed otherwise.

## 2. Memory: the RAM buffer

Frames go into a RAM buffer and a separate thread writes them to the drive, so a slow drive does not slow the camera.

| Pi | Buffer (Settings > Advanced > RAM buffer) | Why |
|---|---|---|
| 8 GB | **4096 MB** | leaves about 3.5 GB for the system, the stacker (up to about 1 GB) and the page cache. At the camera's full rate it holds about 12 seconds of video |
| 4 GB | 2048 MB | the same reasoning |

The default is 1 GB and the value is capped at 70 % of free memory (less what the stacker is known to grow by). The number is **frames of the buffer**, measured once when a recording starts; while it runs nothing shrinks it. When bursts are stacked from memory the buffer is raised to hold at least two bursts if the memory allows, and a notice says so if it does not. The ring is shared memory: it does not count as free, so look at the recorder's and the stacker's sizes in `status.memory` rather than at the free memory alone. To set it without the page: `curl -sk -X PUT -H 'content-type: application/json' -d '{"mb":4096}' https://<pi>:8443/api/capture/buffer`. A bigger buffer is not better: when memory gets tight the kernel starts reclaiming and swapping, which is what stalls a recording.

**Swap.** Raspberry Pi OS swaps to compressed RAM (zram) and the default `vm.swappiness` is 60, which lets the kernel push even a recording buffer into it under pressure. Lower it:

```sh
echo 'vm.swappiness=10' | sudo tee /etc/sysctl.d/90-rustflare.conf
sudo sysctl --system
```

**Memory limits for the stacker.** Raspberry Pi OS switches the memory cgroup controller off, so the stacker's `MemoryMax` is ignored. Enable it once and reboot:

```sh
sudo rustflare-memcg      # adds cgroup_enable=memory cgroup_memory=1 to /boot/firmware/cmdline.txt (a backup is kept)
sudo reboot
```

After the reboot `rustflare-check` says the memory controller is on. If a Pi ever fails to boot after this, put the file `cmdline.txt.bak-before-memcg` back on the boot partition.

## 3. What the package already sets

You do not need to do anything for these; `rustflare-check` confirms them.

- The **recorder** runs at nice -5 with a high CPU weight and is protected from the out-of-memory killer, so it wins any contention.
- Log lines and the small state files are written by a separate low-priority thread: the thread that handles every camera frame never waits for the SD card.
- The **stacker** (always on, enabled by the package) runs at nice 19 with a CPU quota of two cores, only on cores 2 and 3 (a drop-in the package writes once on a Pi, `/etc/systemd/system/rustflare-stack.service.d/10-cpu-pinning.conf`: edit or delete it to change that; the USB and SD-card interrupts are on core 0, and the recorder keeps 0 and 1), in the idle I/O class, and stacks only recordings the recorder has finished. Details and the measurements behind them: [architecture](../project/architecture.md#priorities-and-cpu-placement-on-the-pi) and [the telemetry runs](../project/stacker-telemetry-run-2026-11-22.md).
- If you ran the installer as a normal user, the services run as that user so they can write to the drives the desktop mounts for you (`rustflare-user` shows or changes it; the stacker follows).

## 4. Services: what to keep, what to switch off

A default Raspberry Pi OS Desktop runs a few dozen services. None of the ones below is a performance problem (the whole desktop session idles at well under 1 % CPU), but a few are worth switching off on an instrument.

**Keep (needed):** `rustflare`, `rustflare-stack`, `bluetooth` (the ZWO AM3 over Bluetooth), `avahi-daemon` (the `<name>.local` address), `NetworkManager` and `wpa_supplicant` (Wi-Fi and the hotspot), `ssh`, `systemd-timesyncd` (the Sun's position and the mount's clock depend on the time), `udisks2`, `polkit` and `accounts-daemon` (USB drives mounting and Eject), `dbus`, `systemd-journald`, `systemd-logind`, `cron`.

**Safe to switch off:**

```sh
# package work that can start in the middle of a session (update by hand between sessions instead)
sudo systemctl disable --now apt-daily.timer apt-daily-upgrade.timer
sudo systemctl mask packagekit              # the desktop's package manager
# NFS helpers: not needed unless you mount network shares, and rpcbind listens on the network
sudo systemctl disable --now nfs-blkmap rpcbind rpcbind.socket
sudo systemctl disable --now man-db.timer
```

Update the system yourself, with the Pi idle: `sudo apt update && sudo apt full-upgrade`, then reboot.

**Think twice: the desktop (`lightdm`, the compositor, the panel, the file manager).** It takes roughly 0.3 to 0.5 GB of RAM and no measurable CPU. It is also what mounts a USB drive for your login and what lets Eject work (the drive services only answer an active local session). A fully headless Pi (`sudo systemctl set-default multi-user.target`) saves that memory but needs another way to mount the drive (the `fstab` line in section 1) and has not been tested here. On an 8 GB Pi with a 4 GB buffer it is not worth the trouble.

## 5. Network, power and heat

- **Power:** use the official 27 W supply (or one that really delivers 5 V at 5 A; with a supply the Pi does not recognise as 5 A it keeps all USB ports to 600 mA together, which a camera plus a drive can exceed: [Troubleshooting](troubleshooting.md#raspberry-pi-5-the-usb-current-limit) says how to check and the one safe way to lift that). A weak supply shows as under-voltage in `vcgencmd get_throttled` (and in `rustflare-check`) and as camera or drive disconnects.
- **Heat:** with the stacker working the Pi 5 reached 70 C in the open with no throttling; use the active cooler or a case with a fan for a day in the sun.
- **Wi-Fi power saving** can add latency to the phone's live view. To switch it off for your connection: `sudo nmcli connection modify "<connection name>" 802-11-wireless.powersave 2` (not measured here).
- **The hotspot** for use away from home is described in [Field networking](hotspot.md).

## 6. Checking later

`rustflare-check` any time (it takes a second). To see how the stacker behaves next to a recording, read its telemetry: [Stacking](stacking.md#telemetry-how-it-behaves-next-to-a-recording).
