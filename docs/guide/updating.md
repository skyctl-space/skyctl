# Updating

An update restarts the service, so do not update in the middle of an observation. Your settings and captures are kept.

## With a downloaded package

Each release has a package for the Raspberry Pi (arm64) and one for an x86-64 Linux computer (amd64), and a checksum file, on the [releases page](https://github.com/skyctl-space/skyctl/releases). Download both, check, install:

```sh
sha256sum -c --ignore-missing SHA256SUMS      # the .deb must say OK
sudo apt install ./skyctl_*_$(dpkg --print-architecture).deb      # installs or upgrades (the arm64 or the amd64 one)
```

There is no update command on the computer: it only changes when you install a package (or run `apt upgrade` with the repository below).

## Moving from RustFlare to SkyCtl (version 0.25.0) <!-- rustflare-legacy -->

<!-- rustflare-legacy:begin -->
SkyCtl was called RustFlare up to version 0.24. Version 0.25 is the first under the new name, and it is the same program: your settings, the guiding calibration, the pointing offset, the calibration masters and the recordings are kept, and nothing on a capture drive is moved or renamed (a drive that has a `rustflare` folder keeps using it). Do this once, when no recording is running:

```sh
sudo systemctl stop rustflare rustflare-stack            # stop the old service
sudo cp -a /etc/default/rustflare /root/rustflare.default.bak 2>/dev/null; sudo tar czf /root/rustflare-state.tgz --exclude=rustflare/captures -C /var/lib rustflare   # a backup of the settings (not the recordings)
curl -fsSL https://skyctl-space.github.io/skyctl/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://skyctl-space.github.io/skyctl stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo rm -f /etc/apt/sources.list.d/rustflare.list
sudo apt update && sudo apt install skyctl
```

**A box that still has the old apt line** (`deb ... https://ddompe.github.io/rustflare stable main`, from the manual of the old name) keeps it, and keeps running the version it has, until its first upgrade. That address no longer belongs to the project's own site: for three months (after the release of 0.25) a small signed copy of the repository is served there, holding the current `skyctl` and the small package `rustflare` that makes apt move the box. So `sudo apt update && sudo apt full-upgrade` on such a box installs both (use `full-upgrade`: a plain `apt upgrade` keeps back a package that needs a new one), and the package then rewrites the old line to the new address. After the three months the old address stops answering and a box that has not been upgraded sees an error on `apt update` for that source: do the steps above then, the new address works already. <!-- rustflare-legacy -->

**What the package does for you:** the service account `rustflare` is renamed `skyctl` with the same user number (so every file it owns stays its own), `/var/lib/rustflare` becomes `/var/lib/skyctl` (a link is left at the old path), the settings you had in `/etc/default/rustflare` go to `/etc/default/skyctl` under their new names, the login you chose with `rustflare-user` is kept, the permission files are replaced, and the services are switched on again (left off if you had switched the old one off).

**Check:** `systemctl is-active skyctl` says `active`; open `http://<your-pi>.local:8080` as before. The status bar shows the new version, and your drive, site and calibration are there. If you had a password, the browser asks for it once more (the login name changed from RustFlare to SkyCtl). The commands are now `skyctl-diag`, `skyctl-user`, `skyctl-hotspot`, and so on; the old names still work for one release. The settings names start with `SKYCTL_`; the old `RUSTFLARE_` names still work until version 0.27 (the status bar says when one is in use). On an iPhone, delete the Home Screen icon and add it again to see the new name.

**If something is wrong, go back:**

```sh
sudo systemctl stop skyctl skyctl-stack
sudo apt remove skyctl
sudo rm /var/lib/rustflare && sudo mv /var/lib/skyctl /var/lib/rustflare     # only if /var/lib/rustflare is a link
sudo usermod -l rustflare -d /var/lib/rustflare skyctl && sudo groupmod -n rustflare skyctl   # only if the account was renamed
sudo apt install --allow-downgrades rustflare=0.24.0-1
sudo mv /etc/default/rustflare.migrated-to-skyctl /etc/default/rustflare 2>/dev/null     # your old settings, if you had edited them
sudo systemctl restart rustflare
```

and tell us what you saw (`sudo skyctl-diag`, or `sudo rustflare-diag` after going back, makes one file to send).
<!-- rustflare-legacy:end -->

## Tracking and guiding after an update or a restart

If the service restarts while a real camera is tracking (an update, a crash, a reboot of the Pi), the tracker and then guiding start again by themselves once the camera and the mount are back and the target is found, within 15 minutes of the restart; a notice says so. The Sun is held where it was (the middle of the frame, or the place you held). Pressing **Stop tracking** or **Stop guiding** first means nothing is resumed. A sequence (bursts, lanes) that was recording is started again too ([Record](record.md#a-sequence-that-carries-on-by-itself)); tracking and guiding are not started by that, they come back only as described here. (Tracking and guiding: not for the simulated camera.)

## With the signed apt repository

With the repository, the Pi installs and upgrades SkyCtl with plain `apt`, and every package is checked against the project's signature. Set it up once on each Pi:

```sh
curl -fsSL https://skyctl-space.github.io/skyctl/skyctl.gpg | sudo tee /usr/share/keyrings/skyctl-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/skyctl-archive-keyring.gpg arch=$(dpkg --print-architecture)] https://skyctl-space.github.io/skyctl stable main" | sudo tee /etc/apt/sources.list.d/skyctl.list
sudo apt update && sudo apt install skyctl
```

After that, `sudo apt update && sudo apt upgrade` updates SkyCtl along with the system.

## Updating from a script

`apt install ./file.deb` keeps your edited `/etc/default/skyctl` automatically. With plain `dpkg -i` from a script or ssh (no terminal), dpkg stops at its "configuration file modified" question and the upgrade is left half-done. Use `sudo dpkg --force-confold -i skyctl_*.deb` instead (or `sudo apt install ./skyctl_*.deb` in a terminal, where you can answer N).

## Checking the version

The installed version is shown at the right of the status bar at the bottom of every screen (a package built on a computer with `scripts/pi-deploy.sh` says `local` and the commit it was built from), or run `dpkg -s skyctl`. See [Settings](settings.md#version-and-acknowledgements).

## Release packages and local builds

A release is made by pushing a tag `vX.Y.Z`; the release workflow builds the arm64 and the amd64 packages and publishes them with one `SHA256SUMS`. During development a package built from a checkout with `scripts/pi-deploy.sh user@host` (it builds, installs and refuses while a recording runs) carries a version like `0.8.2+dev<date>.<commit>`, which sorts above the release it is based on, so the next release still upgrades it.
