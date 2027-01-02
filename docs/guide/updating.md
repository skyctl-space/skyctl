# Updating

An update restarts the service, so do not update in the middle of an observation. Your settings and captures are kept.

This page is for Linux. The desktop apps update their own way: [Windows](windows.md#updating), [macOS](macos.md#updating).

**Updating from the app (1.0.0-beta5 and newer).** Open the gear at the top right of any screen and choose **Settings > Updates**, or press the version number in the corner of the status bar. There SkyCtl says whether a newer version exists and what changes in it, and can **Install** it, **Go back** to an older version, or **Stay on this version (pin)**. The sections below say what each does.

> **Not tried on real equipment yet.** Looking for updates, Install, Go back, the pin and the automatic way back are tested on simulators and in containers only. They have not run on a real Raspberry Pi, nor on a real Windows or macOS install. Until they have, do not rely on them on the evening of an important observation: update in daylight, with the computer idle, and keep the terminal steps below at hand. Tell us how it went ([Sending diagnostics](sending-diagnostics.md)).

### What the settings copy is

Before every Install and every Go back, SkyCtl copies the folder where it keeps your settings, `/var/lib/skyctl` on Linux (`skyctl.json` and the files next to it: profiles, optical setups, plans, calibration and the like). It leaves out the recordings, the logs, the update history (your notes and "good" marks) and big files that can be fetched again, and it never touches those. The copy is named after the version being left, so that **Go back** can offer the settings that version knew; the newest 20 copies are kept. Why it matters: a newer version may write settings in a form an older one cannot read, and an older version then starts that section from its defaults. Going back with the copy from when you left avoids that. Going back with today's settings keeps what you changed since, at the price of that risk.

### Linux and the desktop apps

| | Linux (Raspberry Pi, x86-64 computer) | Windows and macOS apps |
| --- | --- | --- |
| Where | Settings > Updates | Settings > Updates, and the tray menu's *Check for updates* |
| Install and Go back | Done by the computer with `apt`, from the signed repository or a kept installer | Done by the app: it downloads the version and checks its signature |
| Internet to go back | Not needed for the last three versions you ran and the ones you marked good | Always needed: the app keeps no installer |
| A version that does not start | Put back by itself, with its settings, after 4 minutes | SkyCtl asks whether to go back |
| Pin | Holds the app and its camera-library and sky-picture packages | The app refuses every other version |
| Before 1.0.0-beta5 | Terminal steps below | Download that version's installer from the releases page and run it |

## With a downloaded package

Each release has a package for the Raspberry Pi (arm64) and one for an x86-64 Linux computer (amd64), and a checksum file, on the [releases page](https://github.com/skyctl-space/skyctl/releases). Download both, check, install:

```sh
sha256sum -c --ignore-missing SHA256SUMS      # the .deb must say OK
sudo apt install ./skyctl_*_$(dpkg --print-architecture).deb      # installs or upgrades (the arm64 or the amd64 one)
```

There is no update command on the computer: it only changes when you install a package (or run `apt upgrade` with the repository below).

## The colour sky picture is a package of its own

The colour pictures of the sky map (about 83 MB) are not part of `skyctl`: they are the package `skyctl-sky-colour`, which changes a few times a year, so an update of the program does not download them again. `skyctl` depends on it (since 0.30.1: the pictures are part of the product), so `sudo apt install skyctl` and `sudo apt upgrade` always bring both. A computer where the package is missing anyway (a development install, a forced removal) still works: the map draws the all-sky picture of its data pack instead, with one line in Settings > Sky that says how to add them: `sudo apt install skyctl-sky-colour`.

- **Updating from 0.30.0 or older** moves the pictures from one package to the other. With the repository, `sudo apt update && sudo apt upgrade` does it in one go. Plain `apt-get upgrade` keeps `skyctl` back for one round, because the update needs a package that is new to your computer: use `sudo apt install skyctl` (or `apt-get dist-upgrade`).
- **With downloaded files** (no repository): the colour package is on its own release page, `sky-colour-<version>` on the [releases page](https://github.com/skyctl-space/skyctl/releases) (named like `skyctl-sky-colour_0.1.0.beta.5-1_all.deb`: it is the same file for a Pi and a computer). Install it with the program and the driver packages (below), all in ONE command: `sudo apt install ./skyctl_*_$(dpkg --print-architecture).deb ./skyctl-sky-colour_*_all.deb ./skyctl-driver-*_$(dpkg --print-architecture).deb`. The program needs them, so apt refuses it alone.
- The pictures are for non-commercial use: [Sky](sky.md).

## The camera libraries are packages of their own

The libraries the makers publish for their cameras, filter wheels, focusers and rotators are not part of `skyctl` either: there is one package per maker, `skyctl-driver-zwo`, `skyctl-driver-toupcam`, `skyctl-driver-qhy` (with its camera firmware), `skyctl-driver-playerone` (the filter wheel) and `skyctl-driver-svbony`. They change when the makers publish a new library, so a new ASI camera can be supported by updating one small package (the ZWO one is about 1.6 MB on a Pi) without touching the program. `skyctl` depends on all five, so `sudo apt install skyctl` and `sudo apt upgrade` bring and update them; you install nothing by hand, and the files are where they always were, in `/opt/skyctl/lib/`. Each package has its maker's licence or notice in `/usr/share/doc/<package>/`. The version of a driver package is the maker's SDK version (the ZWO one `1.42-2`, the ToupTek one `60.33015.20261024-2`); the last number counts our own repackaging.

- **Updating from 0.30.0 or older** moves the libraries from the program's package to theirs, the same way as the pictures: `sudo apt update && sudo apt upgrade` (or `sudo apt install skyctl`) takes everything in one go, and nothing is lost.
- **With downloaded files**, each maker's package is on its own release page (`driver-<maker>-<version>`, with the file for the Pi and the one for a computer), and goes in the same single `apt install` command as above.

## Which account the service runs as

The first time you install SkyCtl with `sudo apt install` from a normal login, the service is set to run as that login (so the drives the desktop mounts for you are writable). **Only then**: an update, a reinstall or `apt upgrade` never changes the account again, so a choice made with `sudo skyctl-user skyctl` (the dedicated account) or `sudo skyctl-user <login>` stays. `skyctl-user` also rewrites the polkit rules that let the recorder start the stacker, power the computer off, collect diagnostics, rename the computer and use the remote-access helper, so they always name the account that runs the service.

## Coming from RustFlare 0.24 or older <!-- rustflare-legacy -->

<!-- rustflare-legacy:begin -->
SkyCtl was called RustFlare up to version 0.24. Versions 0.25 and 0.26 moved a computer over from the old name by themselves (the service account, `/var/lib/skyctl`, the settings, the apt line); **version 0.27 no longer does**. A computer that still has the old package `rustflare` cannot install 0.27 directly (the package says so and changes nothing): go through 0.26 first, once, when no recording is running. On the [0.26.0 release page](https://github.com/skyctl-space/skyctl/releases/tag/v0.26.0) download `skyctl_0.26.0-1_<arch>.deb` (arm64 or amd64) **and** `rustflare_0.25.0-1_all.deb`, and install the two in one call:

```sh
sudo apt install ./skyctl_0.26.0-1_$(dpkg --print-architecture).deb ./rustflare_0.25.0-1_all.deb
```

Then check that `systemctl is-active skyctl` says `active` and that the page shows your drive, site and calibration, and update to the current version as usual. Your settings, calibrations and recordings are kept; a capture drive that has a `rustflare` folder keeps using it, for good, and nothing on it is moved.

**What 0.27 removed:** the old `RUSTFLARE_*` setting names are no longer read (use `SKYCTL_*`: the package already copied the lines of an edited `/etc/default/rustflare` to `/etc/default/skyctl` in 0.25 and 0.26, and `/etc/default/rustflare` is no longer read either); a `rustflare.json` that was never copied to `skyctl.json` is no longer copied; the old commands `rustflare-diag`, `rustflare-user` and the others are gone (the package `rustflare`, which only held links to the new ones, can be removed with `sudo apt purge rustflare`); the `rustflare://` addresses of the MCP helper are not understood; and the hotspot profile `RustFlare-hotspot` is no longer found by itself (the Settings page offers to take it over: [Field networking](hotspot.md)). A computer that still follows the old apt address (`ddompe.github.io/rustflare`) gets nothing newer than 0.26 from there: put the line of the [apt repository](#with-the-signed-apt-repository) in its place.
<!-- rustflare-legacy:end -->

## Tracking and guiding after an update or a restart

Stopping or restarting the service (`systemctl stop` or `restart`, and every package update) ends SkyCtl cleanly: it puts the last camera settings and the cooler's target on file, writes the frames still buffered in RAM to the drive, and stops and lets go of the mount. The flush of a long burst can take a while: systemd waits up to 3 minutes (`TimeoutStopSec=180`) and then kills the process, and the frames not yet written are lost. Wait for a recording to finish before updating (the deploy script refuses during one). A power cut, a crash or a kill skips all of this.

If the service restarts while a real camera is tracking (an update, a crash, a reboot of the Pi), the tracker and then guiding start again by themselves once the camera and the mount are back and the target is found, within 15 minutes of the restart; a notice says so. The Sun is held where it was (the middle of the frame, or the place you held). Pressing **Stop tracking** or **Stop guiding** first means nothing is resumed. A sequence (bursts, lanes) that was recording is started again too ([Record](record.md#a-sequence-that-carries-on-by-itself)); tracking and guiding are not started by that, they come back only as described here. (Tracking and guiding: not for the simulated camera.)

## What a restart keeps and what it forgets

A restart of the service (an update, `systemctl restart`, a crash, a reboot) keeps what is in the settings file and the drive, and forgets what only lived in the running program.

**Kept:** the site, the optical setups and the current optics (focal length, multiplier, pixel size, the binning typed in the setup), the profile, the camera's controls (gain and the others, as of their last change), the guiding calibration (for its pier side), the mount's park and pointing offsets, the session log when it was on, the cooler's target (comes back by itself for 15 minutes, see [Camera](camera.md)), the tracking mode and guiding (come back by themselves for 15 minutes when the camera and the mount are back), a recording sequence that was running, the calibration masters, the preview's **auto-stretch** switch and the power settings. Also kept and put back (since 2026-12-31):

| What | After a restart |
| --- | --- |
| Tracking on an **anchor** (a place you held, not a Sun or Moon disc or a planet) | put back like the other tracking modes, within 15 minutes, at the place it held at the last save (at most 20 seconds before the restart; the anchor follows its patch of the picture, so this is where that patch was). If the frame is not the one it was held in any more (another binning or region), the place is outside the picture and nothing is put back: a notice says so, hold it again. Stopping the tracking yourself means nothing is put back |
| The camera's **binning and region (ROI)** | put back when the same camera opens first after the start, by the same steps as pressing them (the camera idle). Only that camera's own: another camera starts unbinned, full frame |
| **Still (long exposure) mode** | put back with the camera, as above; the page still sends its own mode when it loads, and the computer then takes that mode |
| **Power off when done** (armed) | stays armed, with a notice saying so, and its 24 hours do not start over. **Waiting for a recording to finish:** kept as it is. **A recording or sequence was running at the restart:** kept only when it really starts again by itself (*Resume an interrupted sequence* on in More, the plan inside its time window). The notice then says that the computer switches off only if the recording that starts again finishes by itself: if that recording is stopped or fails, the computer stays on, as always. It is dropped, with a notice that says why, when nothing starts it again (auto-resume off, the resume cancelled, refused or given up, or a run "until Stop" or a calibration that is never resumed), when the computer may not switch itself off any more, or when the 24 hours from the first arm run out. Once the recording has finished and the countdown is on, a restart ends it. A night run that a *Manage* key from another page started or touched leaves the computer on, restart or not |

**Forgotten, set it again after a restart:**

| What | After a restart |
| --- | --- |
| The faint-object stretch | off |

**The session log and the cooler.** A session log you had on stays on: SkyCtl starts a new log file after the restart or the reboot (when the capture drive is not there yet, as soon as it is). Ejecting the drive, a failed write and the log's size limit switch it off, and then it stays off. When a camera's cooler was on before a restart of the service and is not on now, the status bar says so once. SkyCtl switches no cooler on because of that message and sends it nothing: switch it on again if you want it. A cooler that came back by itself (see [Camera](camera.md#cooler-cooled-cameras)) is not mentioned. The message waits up to two minutes for the camera to open. After a reboot or a power cycle there is no such message.

Settings that a page keeps in its own browser (the exposure of each mode, the last screen) are not on the computer: another phone starts from the computer's values.

## Looking for updates from the app

On a SkyCtl installed from the apt repository, **Settings > Updates** says which version runs, whether a newer one exists and what changes in it (a short "In short", and "Before you update" when something needs your attention). The computer looks once a day by itself when it has internet (the switch "Look for updates by itself" turns that off) and never installs anything by itself. **Look for updates** asks now. With no internet the page says so calmly and shows what the computer knew at the last look.

The version in the status bar's corner is a button that opens this page; when a newer version exists it carries a short "available" badge. A build made on your own computer (`(local ...)` in the status bar) is not installed from the repository, so the page offers nothing for it.

The page also lists the versions this computer has run, from 1.0.0-beta5 on. Write a note on any of them, and mark one **good**: notes and marks stay on the computer through updates.

## Installing, going back and pinning from the app

When a newer version exists, **Settings > Updates** shows **Install**. It asks once and says what will happen: your settings are copied first, the version you run stays on the computer, SkyCtl restarts (about a minute without the page, on every phone and computer), and until it is back nobody can start a recording, a run or a Go to. Install is greyed, with the reason written under it, while a recording, a run, a Go to, tracking or guiding is going, and while the version is pinned. Only an admin can use it.

**If the new version does not start**, the computer notices: when it does not answer within 4 minutes, or stops again in its first minute, the computer puts the previous version back with the settings it had, by itself, and the page says so in a red box that stays until you read it (the status bar's corner says "went back"). Nothing tries that version again by itself.

**Going back to an older version** works the same way: pick it in the list and press **Go back**. You choose the settings: the copy taken when you left that version (the default; the page lists what that undoes), or today's settings. Today's are copied first either way. An older version reads what it knows of newer settings and starts a section it does not understand from its defaults, which is why the copy is the default. Recordings, calibration frames, logs, your notes and the "good" marks are never touched. The versions you can go back to start at 1.0.0-beta5; older ones are done from a terminal (see below). The computer keeps the installers of the last three versions it ran and of every version you marked good, so going back works in a field with no internet; other versions are downloaded.

**Stay on this version (pin)** holds the app together with its camera-library and sky-picture packages (`apt-mark hold`): neither the app nor `apt upgrade` changes them until you turn the pin off. Install and Go back are greyed while it is on.

On a computer where a package tool cannot take a version away without removing something, the page says so and changes nothing.

## Going back from a terminal

Versions before 1.0.0-beta5 have no Updates page, so going back to one is done with apt, from a terminal on the computer. Take a copy of `/var/lib/skyctl` first (without `captures`), stop the service, install the version, and start it again:

```sh
apt-cache madison skyctl                                   # the versions the repository has
sudo systemctl stop skyctl
sudo apt-get install --allow-downgrades --no-remove skyctl=<version>
sudo systemctl start skyctl
```

apt refuses a version older than 0.30.1 (the camera-library packages would have to go, and `--no-remove` says no). From there, **Settings > Updates** takes over again.

## With the signed apt repository

With the repository, the Pi installs and upgrades SkyCtl with plain `apt`, and every package is checked against the project's signature. Set it up once on each Pi:

```sh
curl -fsSL https://apt.skyctl.app/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://apt.skyctl.app stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

After that, `sudo apt update && sudo apt upgrade` updates SkyCtl along with the system.

**The address moved to skyctl.app (2026-12).** The repository is now at `https://apt.skyctl.app`. A computer set up earlier with `https://skyctl.space/skyctl` keeps working with no action: the address is sent on to the new one, and the signature check does not depend on the address. To use the new address, replace the `deb` line in `/etc/apt/sources.list.d/skyctl.list` with the one above (the key file stays as it is).

**If your computer still uses `https://skyctl-space.github.io/skyctl`, change it: `apt update` fails on that address** (GitHub redirects it to plain `http`, which apt refuses). Run once:

```sh
sudo sed -i 's#https://skyctl-space.github.io/skyctl#https://apt.skyctl.app#' /etc/apt/sources.list.d/skyctl.list && sudo apt update
```

If your file is `skyctl.sources` (the deb822 format), put that name in the command. The key file and the `signed-by` line stay as they are.

## Updating from a script

`apt install ./file.deb` keeps your edited `/etc/default/skyctl` automatically. With plain `dpkg -i` from a script or ssh (no terminal), dpkg stops at its "configuration file modified" question and the upgrade is left half-done. Use `sudo dpkg --force-confold -i skyctl_*.deb` instead (or `sudo apt install ./skyctl_*.deb` in a terminal, where you can answer N).

## Checking the version

The installed version is shown at the right of the status bar at the bottom of every screen (a package built on a computer with `scripts/pi-deploy.sh` says `local` and the commit it was built from), or run `dpkg -s skyctl`. See [Settings](settings.md#version-and-acknowledgements).

## Release packages and local builds

A release is made by pushing a tag `vX.Y.Z`; the release workflow builds the arm64 and the amd64 packages and publishes them with one `SHA256SUMS`. During development a package built from a checkout with `scripts/pi-deploy.sh user@host` (it builds, installs and refuses while a recording runs) carries a version like `0.8.2+dev<date>.<commit>`, which sorts above the release it is based on, so the next release still upgrades it.
