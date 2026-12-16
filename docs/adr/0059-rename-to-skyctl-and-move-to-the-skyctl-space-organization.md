# 0059. Rename to SkyCtl and move to the skyctl-space organization

- Status: Accepted (simulators, unit tests and package-script tests in containers without systemd; a real box and a real systemd have not run it yet: the owner's Pi goes first)
- Date: 2026-12-14
- Design: the migration plan of 2026-12-14 (an audit of where the name lives, the compatibility policy, the GitHub steps and the owner's decisions at its end)
- Related: [0010](0010-debian-package-and-updates.md) (the package), [0016](0016-optional-https-and-password.md) (the password), [0043](0043-bundle-zwo-sdk-libraries.md) (the libraries in `/opt`), [0021](0021-use-profiles.md) (nothing is hidden because of a profile), [0023](0023-mount-site-and-time-sync.md)

The names in the ADRs written before this one are historical: they say RustFlare, `/opt/rustflare`, `rustflare-diag` and `RUSTFLARE_BIND`, because that is what the product was called when they were decided. They are not rewritten. Where a command in an older ADR is still copied by people, a one-line "Now:" note says what it is today (0010, 0016, 0043).

## Context

The project was named RustFlare. The name uses Rust's, which the Rust Foundation's trademark policy allows for a repository and grants less for a product brand, and it says nothing of what the product does for a Sun, Moon and planet imager that will also grow a deep-sky side. The owner chose **SkyCtl** (decision of 2026-12-14), and a home for it: the organization `skyctl-space` (the old Tauri prototype that lived there is renamed `skyctl-tauri-proto` and archived first). The program is in use on a handful of boxes (a Raspberry Pi 5 among them) that hold settings, a guiding calibration, calibration masters and recordings; a rename that loses any of them, or leaves two servers fighting for the camera and the port, is worse than no rename.

## Decision

**1. The map.** The name changes everywhere it is the product's, once, by a script that can be run again (`scripts/rename-to-skyctl.sh`, the rules in `scripts/rename-map.tsv`):

| What | Before | Now |
|---|---|---|
| Name in text (decision D7) | RustFlare, Rustflare | **SkyCtl** (never "Skyctl"); commands, packages and paths are lower case |
| Repository, package | `rustflare` | `skyctl` |
| Crates | `rustflare-<x>` | `skyctl-<x>`; `publish = false` (nothing is published to crates.io) |
| Binaries | `rustflare-server`, `-stack`, `-diag`, `-user`, `-hotspot`, `-check`, `-memcg` | `skyctl-...` |
| Install folder, units, account | `/opt/rustflare`, `rustflare*.service`, user and group `rustflare` | `/opt/skyctl`, `skyctl*.service`, user and group `skyctl` |
| Settings | `/etc/default/rustflare`, `/var/lib/rustflare/rustflare.json`, `/var/lib/rustflare-diag` | `/etc/default/skyctl`, `/var/lib/skyctl/skyctl.json`, `/var/lib/skyctl-diag` |
| Environment | `RUSTFLARE_*` | `SKYCTL_*` |
| polkit, udev, journald | `50-rustflare-{stack,poweroff,diag}.rules`, `99-rustflare.rules`, `50-rustflare-persistent-journal.conf` | the same with `skyctl` |
| Hotspot | profile `RustFlare-hotspot`, SSID `RustFlare-<host>` | `SkyCtl-hotspot`, `SkyCtl-<host>` for a new profile |
| HTTP realm, OpenAPI title, MCP | `RustFlare`, `RustFlare API`, `rustflare://`, server `rustflare` | `SkyCtl`, `SkyCtl API`, `skyctl://`, server `skyctl` |
| New files' creator field | `Rustflare` (FITS `SWCREATE`, SER observer) | `SkyCtl`; old files are never rewritten (raw data is the product) |
| Browser storage | `rf-*`, `rf.*` | **unchanged** (per origin, which does not change) |

**2. What is NOT renamed**, on purpose: the bodies of the ADRs and dated reports (above); the licence's copyright line ("Rustflare contributors", the authors as they were); the capture-drive folder (see 4); third-party names; the sponsors link (it belongs to the person). `scripts/rename-to-skyctl.sh --check` lists what still says the old name and fails on anything that is not marked `rustflare-legacy` (a line, a block or a file) or listed in the map.

**3. Compatibility for two minor releases (0.25 and 0.26; removed in 0.27).**
- Environment: every `RUSTFLARE_X` that has no `SKYCTL_X` is copied to `SKYCTL_X` at the very start of `main`, before any thread exists (`skyctl_core::env::adopt_legacy_names`), so clap's `env =`, the vendor-library loaders (whose order, the variable first, then the bundled copy, then the system, is unchanged) and every switch read the new names only. The log says "RUSTFLARE_BIND is deprecated, use SKYCTL_BIND (supported until 0.27)" once per name, and one notice in the status bar (`notice.old_environment_names_are_still_used`, in the server's catalog and translated) names them. Both set: the new one wins.
- The settings file: on the first start, when `skyctl.json` is absent and `rustflare.json` is next to it, it is **copied** (never renamed, so a rollback finds the old file as it was).
- The old commands: the transitional package (below) ships `/usr/bin/rustflare-{stack,diag,user,hotspot,check,memcg}` as links, and `/opt/rustflare/rustflare-server`.
- The hotspot: an existing profile `RustFlare-hotspot` is found and used (the phone has that Wi-Fi saved); only new profiles get the new name.
- The MCP script accepts `rustflare://` resource addresses and the old password variable.
- The About block says SkyCtl was called RustFlare up to 0.24.

**4. The capture-drive folder keeps its name.** A drive that holds `<mount>/rustflare` (or `/home/<user>/rustflare`) keeps using it, as it is, forever: recordings are never split over two folders and nothing on a drive is moved. Only a drive chosen fresh gets `skyctl`. The saved choice is read from the settings (UUID plus relative path), so it is unaffected either way (`storage::capture_folder`).

**5. The package.** `skyctl` (`Breaks` and `Replaces` `rustflare (<< 0.25.0~)`, versioned, as Debian policy has it for a rename; not an unversioned `Conflicts` plus `Provides`, which would make the two uninstallable together) ships the keyring of the apt repository (`/usr/share/keyrings/skyctl-archive-keyring.gpg`, the same key). The maintainer scripts do the move, each step safe to run twice:
- **preinst** notes whether the person had switched the old service off (the old main unit off and its crash recorder on: when apt deconfigures the old package its prerm switches all three off, so that is the only sign of a choice).
- **postinst**: stops any unit of the old name; renames the service account in place (`usermod -l`, `groupmod -n`: the same user and group number, so the files it owns here and on a drive stay its own; if a process still holds it, a new account is made and the folders are handed to it); moves `/var/lib/rustflare` (and `-diag`) to `/var/lib/skyctl` once and leaves a symlink at the old path (so an absolute path saved in the settings still resolves; the new units use the real folder); copies the drop-ins that name a login user (`skyctl-user` mode) with the account renamed; adds the active lines of an edited `/etc/default/rustflare` to `/etc/default/skyctl` under the new names and sets the old file aside as `rustflare.migrated-to-skyctl`; writes the three new polkit rules for the account the service really runs as and deletes the three old ones (the old `postrm` forgot the diagnostics one); removes the old journald file when it is unmodified; rewrites exactly the apt source the manual published (anything edited is left alone, with a message); enables the new units unless the old service had been switched off.
- **`/etc/default/skyctl`** is a conffile that never changes between versions (so dpkg never asks): the lines a person may change are comments showing the defaults, and the data directory is the one line that is set (the program's own default is a relative folder). dpkg's `mv_conffile` is not used: it assumes the old and new conffile belong to one package.
- **The transitional package** `rustflare` 0.25.0-1 (architecture all, section oldlibs, `Depends: skyctl`; `scripts/build-transitional-deb.sh`, no Rust) carries the command links and a preinst that stops and disables the old units (the old prerm does nothing on an upgrade, and the new package has no unit of that name). It is in the same release as the `skyctl` packages and in the apt repository for both architectures, and it is removed from the repository in 0.27.
- A systemd that refuses a `StateDirectory=` that is a link is not a problem: the link is at the OLD path, which only an old unit (a rollback) would name, and the rollback recipe moves the real folder back first.

**6. Going back** is the recipe in the message to users and in the manual (Updating): stop, `apt remove skyctl`, move the folder back, rename the account back, restore `/etc/default/rustflare` from the set-aside file, install the old package. The upgrade test runs it.

**7. The addresses move in a second step.** This change does not touch the repository address, the Pages address, the vendor manifest's `repo`, `Documentation=` in the units or the apt line a person's box gets: they change after the transfer with `scripts/rename-to-skyctl.sh --urls` (the lines that must keep the old address for the bridge are marked and left alone). The site starts on the GitHub address (`skyctl-space.github.io/skyctl`); `skyctl.space` (owned, verified for the organization) comes later, when the apt URL can stay put for good. The old Pages address dies with the transfer (GitHub does not redirect Pages), so a small user-site repository serves, for three months, a signed stub repository with the transitional package, and the current `skyctl` packages, under the old address; and nobody ever creates a repository `ddompe/rustflare` again (it would end every redirect).

**8. The merge queue.** `ci.yml` runs on `merge_group`; after the move the ruleset requires `CI passed` and a squash merge queue.

## Alternatives considered

- Keep the account `rustflare` — a permanent old name in `ps` and `ls -l` of every box; or create `skyctl` next to it and leave the old one — two accounts, ownership split. Renaming in place with the same number is one account and nothing to chown.
- Rewrite the ADRs — it rewrites history and a 35-file diff nobody can review; the index says the names are historical.
- No aliases (a hard cut) — a box with a password in `/etc/default/rustflare` would start without one. Aliases for two minor releases cost one small module.
- `Conflicts` plus `Provides: rustflare` instead of a transitional package — only one of them could be unpacked, and the old units would not be stopped.
- Move the data folder without a link — an absolute path saved in the settings (the default captures folder) would point nowhere.
- Rename the drive folder — never: raw data is the product and a drive's recordings are not split or moved.
- A new repository instead of a transfer — stars, issues, releases, the signing-key secrets and the redirects would be lost.

## Consequences

- One scripted, repeatable rename (about 2,000 lines in 330 files); a branch that was open during it is fixed by running the script on it.
- For a release, two names exist for commands, settings and the package; the code that says the old name is marked `rustflare-legacy` and found with one search, and is deleted in 0.27 (`rustflare` link package, `RUSTFLARE_` aliases, the config copy, the hotspot fallback, the old keyring file, the stub repository).
- Browsers ask for the password once more (the HTTP realm changed), and an iPhone's Home Screen icon keeps its old label until it is added again.
- A box that is neither on the old apt address nor reads the message gets nothing new after the stub is retired: the message and the manual say so.
- Not yet run on a real systemd: whether it accepts the moved folder and the copied drop-ins is what the owner's Pi shows first (`docs/project/hardware-checklist.md`).

## Addendum (0.27): the compatibility is removed

As decided above, 0.27 removes the `RUSTFLARE_*` aliases, the copy of `rustflare.json`, the `rustflare-*` links and the transitional package, the old hotspot profile, the `postinst` migration (account, folders, `/etc/default/rustflare`, apt line), the old key file names, the stub of the old address in `apt-repo.yml` and the CI job *Upgrade from RustFlare*. Kept on purpose: the capture folder `<mount>/rustflare` on a drive (never moved), and a `preinst` that refuses to install over a package `rustflare` older than 0.25 (a box must go through 0.26 first, otherwise it would start with an empty settings folder next to a running old service; the manual says how). The settings are not lost by any of this: 0.25 and 0.26 copied `rustflare.json` to `skyctl.json` on the first start, and a box that never ran either has to pass through 0.26.
