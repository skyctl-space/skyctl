# 0089. The colour sky picture is a package of its own

- Status: Accepted (by the owner, 2026-12-22)
- Date: 2026-12-22
- Amended: 2026-12-22 (the package is required, see the end)
- Amends: [0075](0075-ship-the-dss2-colour-sky-tiles-non-commercial-with-a-removal-path.md) (where the tiles travel; the licence, the credit and the removal path stand)

## Context

The DSS2 colour pictures of the sky map ([ADR 0075](0075-ship-the-dss2-colour-sky-tiles-non-commercial-with-a-removal-path.md)) were inside the `skyctl` package: 86.7 MB of tiles (webp, which do not compress) in a package of about 24 MB without them, so 101.8 MB for a Raspberry Pi and 105.5 MB for an x86-64 computer in 0.30.0. That has three costs.

- **GitHub refuses a file over 100 MB in git**, and the apt repository's own repository is pushed as git. The packages are the largest files of the repository and 0.30.0 is already over the line (ADR 0088 (the site and the apt repository at skyctl.app): the packages become release assets, and the apt host redirects to them).
- **A Pages site holds 1 GB.** One pool of every release of two architectures, at 100 MB each, meets that within a year.
- **Every app update downloaded the pictures again**, 83 MB, though they change a few times a year. The app changes weekly, and a Raspberry Pi in a field is often on a phone's hotspot.

Everything else in the package is about 24 MB, so the main package would have room to grow if the pictures were not in it.

## Decision

1. **A second binary package, `skyctl-sky-colour`**, `Architecture: all`. It holds exactly the files the pinned colour pack unpacks to (`vendor/sky-colour-manifest.json`, the same sha256 and size check as before, `scripts/fetch-sky-colour.sh`), byte for byte, in `/opt/skyctl/sky/colour/<pack version>/`: the path the server already reads, so the server and the page serve it unchanged. `scripts/build-colour-deb.py` writes the `.deb` (an `ar` archive of `debian-binary`, `control.tar.gz`, `data.tar.gz`; sorted, no time stamps, owner root, so the same inputs make the same file on any machine). `scripts/build-deb.sh` calls it after the app's package. Its licence and credit (CDS, DSS2, ODbL-1.0 for the HiPS, non-commercial use) are in `/usr/share/doc/skyctl-sky-colour/copyright`, and the data licence text is beside the tiles as before; NOTICE.md and More > About say what they said.
2. **(Amended, see the end: it is `Depends` now.) `skyctl` had `Recommends: skyctl-sky-colour (>= 0.1.0~beta.5-1)`**, not `Depends`. apt installs recommended packages by default, so `sudo apt install skyctl` still gives the whole map; `--no-install-recommends`, or removing the package, leaves a small install. The minimum version is the first one that held the pictures, and `scripts/build-deb.sh` refuses to build when `crates/server/Cargo.toml` and the manifest disagree on it.
3. **The app works without it, as a normal state, not an error.** `GET /api/sky/setup` has a field `colour`: `{state: "ready", version}` when a folder of `/sky/colour` holds a `manifest.json`, else `{state: "missing"}` (the highest version wins when there are several). The map asks for the colour tiles only when it says `ready`, and under **the picture's version from that field** (the picture is released apart from the map component, so its version is no longer assumed to be the component's), so a box without the package makes no request for a tile and shows no error: the map draws the data pack's own all-sky picture, as a box built with `SKYCTL_SKY_COLOUR=0` always did. Settings > Sky says it in one calm line, `The colour sky picture is not installed: sudo apt install skyctl-sky-colour` (a key, in English, Spanish and French), and names the version when it is installed.
4. **Versioning.** The package has its own version, the picture's: the pack version `0.1.0-beta.5` becomes `0.1.0~beta.5-1`: the first `-` is written `~` (dpkg sorts `0.1.0~beta.5` before `0.1.0` and `beta.5` before `beta.10`, which is what a pre-release needs), then `-<revision>`, the manifest's `package_revision` (default 1; raised only when the packaging, not the pictures, changes). The package is rebuilt, and published, only when the pinned pack changes. Nothing else ties it to an app version, so an app update never downloads it again.
5. **Hosting.** The `.deb` is an asset of a release of its own, tag `sky-colour-<version with "~" written ".">` (`sky-colour-0.1.0.beta.5-1`), and the asset has the same dotted name, `skyctl-sky-colour_0.1.0.beta.5-1_all.deb` (a `~` in an asset name is not trusted to survive GitHub; the file inside says `0.1.0~beta.5-1`, the name on the disk and in the pool is only a name). `release.yml` creates that release **only when its tag does not exist**, before the app's release, not as "latest"; a build that finds it only compares the sha256 and warns. The apt index (`apt-repo.yml`) collects it into `pool/main/all/`, lists it in the `Packages` of **every architecture** (the Debian repository format for an `all` package when the `Release` file's `Architectures` does not name `all`), and, when the packages are release assets, checks before publishing that the asset exists. The host's redirect for the app's packages is in ADR 0088; **the colour package needs a second rule** (below).
6. **The upgrade from 0.30.0**, where the files move from one package to another, is the standard dpkg recipe: `skyctl-sky-colour` has `Replaces: skyctl (<< 0.30.1)` and `Breaks: skyctl (<< 0.30.1)` (0.30.0 and everything before it hold the pictures; the next release does not). Tried in clean containers (Debian 12): `apt upgrade` and `apt install skyctl` upgrade the app and install the colour package in the same run, the files are the same bytes and the picture is never missing; `dpkg -i` of the colour package alone over 0.30.0 is refused; `--no-install-recommends` upgrades the app and removes the old pictures (nothing else is lost); `apt-get upgrade` (not `apt upgrade`) keeps `skyctl` back because the new package is needed, as it does for any new dependency: `sudo apt install skyctl` or `apt-get dist-upgrade` takes it. CI does the first part again on every package build: a stand-in for the 0.30.0 package, then both new packages, in Debian 12 and Ubuntu 22.04 and 24.04.

### The Cloudflare rule for the colour package (the owner adds it, next to the rule of ADR 0088)

A **Single Redirect** on the host of the apt repository (`apt.skyctl.app`), wildcard pattern, status 302 (301 after the same soak as the first rule), query string not kept:

```
Request URL:  https://apt.skyctl.app/pool/main/all/skyctl-sky-colour_*_all.deb
Target URL:   https://github.com/skyctl-space/skyctl/releases/download/sky-colour-${1}/skyctl-sky-colour_${1}_all.deb
```

`${1}` is what `*` matched, for example `0.1.0.beta.5-1`. The signed `Packages` file keeps `Filename: pool/main/all/skyctl-sky-colour_0.1.0.beta.5-1_all.deb` and the SHA-256 of the file, so apt checks whatever the redirect serves. This rule holds while every colour package is published by the release workflow under the name above; the Site workflow fails before publishing when a file of `pool/main/all` has no such asset. Without the rule (or with `APT_PUBLISH=pages`, where the pool is inside the Pages site) the file is served from where the pool is.

## Alternatives considered

- **Leave the pictures in the app and split the app by architecture**: does not touch the 100 MB limit or the download on every update.
- **Compress or reduce the tiles**: webp does not compress; fewer orders would change the picture and the pinned pack for the sake of packaging.
- **Download the pictures after the install** (a postinst or a button): the box never downloads data on its own ([issue #654](https://github.com/skyctl-space/skyctl/issues/654)), a Pi is often offline, and a download nobody checked against a pin is what ADR 0043 and 0075 avoided. A package is checked by apt against the signed index.
- **`Depends` instead of `Recommends`**: the picture is an enhancement, the app is whole without it; a small install should stay possible (a small SD card, a slow link), and a person who removes the package should not lose the app with it.
- **A package per app release**: the 83 MB would be re-published and re-downloaded with every release for nothing.
- **Put `~` in the asset name**: would be neater (the file's name is its version); not worth a redirect that may not match a name GitHub rewrote, which only shows once the owner has a release to look at.

## Consequences

- The app's package is about 24 MB; the colour package is about 83 MB and is downloaded when it is first wanted and when the pinned pack changes (a bump of `vendor/sky-colour-manifest.json`, with its `version`, is what makes a new package and a new release `sky-colour-<version>`).
- A box that installs a downloaded `skyctl_*.deb` by hand (`apt install ./skyctl_*.deb`) without the apt repository has no source for the recommended package: it gets the colour package from the `sky-colour-<version>` release page, the same way (Updating, in the guide), and the line in Settings > Sky says what to do.
- A local development build (`scripts/pi-deploy.sh`) takes its version from Cargo.toml, which on main can be lower than the release it follows: such a version is also below `0.30.1`, so `Breaks` refuses to install the colour package beside it. Use a version number at or above `0.30.1` for the build (`build-deb.sh --version`), or leave the colour package out of that box (it is not needed to develop).
- The removal path of ADR 0075 is shorter: remove the package, and before a sale do not publish it.
- A new data pack that is large and optional can follow the same pattern (its own package, `Recommends`, its own release tag); nothing here is specific to colour except the names.

## Amendment 2026-12-22: the colour package is required

The owner decided that the picture is part of the product, not an option: **`skyctl` has `Depends: skyctl-sky-colour (>= 0.1.0~beta.5-1)`**, and the `Recommends` is gone (`crates/server/Cargo.toml`; `scripts/build-deb.sh` checks that the `depends` line names the manifest's `package_min`). `apt install skyctl` and `apt upgrade` always bring it; the first upgrade from 0.30.0 takes the new app and the picture together. What stays:

- **The server's tolerance stays** (`GET /api/sky/setup` `colour`: `missing` is a normal state, the map then draws the data pack's own picture, no error): a development box that is not installed from the package, a package removed on purpose with `dpkg --remove --force-depends`, and defence in depth if a file is damaged. The Settings > Sky line (`The colour sky picture is not installed: sudo apt install skyctl-sky-colour`) is still true and is kept as it is; it is no longer something the installer leaves out by choice.
- **`apt remove skyctl-sky-colour` now removes the app with it** (a dependency): `--no-install-recommends` no longer makes a small install, and the Alternatives line that rejected `Depends` is withdrawn. A small local build still leaves the package out with `SKYCTL_SKY_COLOUR=0` (it is then not built, and the Pi script installs what it has).
- The rest (version, release `sky-colour-<version>`, `Replaces`/`Breaks` `<< 0.30.1`, the rule) is unchanged; the vendor libraries follow the same pattern in [ADR 0090](0090-the-vendor-libraries-are-packages-of-their-own-one-per-vendor.md), whose rule covers `skyctl-driver-*` and does not touch the colour rule.

## Addendum 2026-12-25: Windows downloads the same files

The Windows app (ADR 0094) has no packages. The installer carries the map's base data (pack, deep stars, skyview component, with their texts) in `sky\` beside the program, and an update replaces that folder. The colour picture is **optional** there (the amendment above, "required", is about the Linux package):

- The release `sky-colour-<version>` has a second asset, `skyctl-sky-colour_<version>_windows.zip`: exactly the files of the `.deb` and its copyright text (`scripts/build-colour-deb.py --zip`, stored uncompressed, so the bytes are reproducible). `release.yml` publishes it with a new colour release, and adds it to an existing one that lacks it; an asset is never replaced. `vendor/sky-colour-manifest.json` pins its name, size and sha256 (`windows_zip`).
- **The app downloads a data file at run time here**, which ADR 0075 and issue #654 kept the box from doing for tiles: only on the person's request (the installer's question when run by hand, or Download in Settings > Sky), only that one file from this repository's release, and only used when size and sha256 are the pinned ones. A silent install and an update download nothing; a failed download never fails an installation. No tile is ever fetched while the map is used.
- One code path for both (`crates/server/src/skycolour.rs`; the installer runs `skyctl-server --fetch-sky-colour`). The files go to `<state>/sky/colour/<version>/`, which updates keep; a newer pin is offered in Settings, not fetched by itself.
- Linux is unchanged: the package holds the picture, and the download routes answer that.

