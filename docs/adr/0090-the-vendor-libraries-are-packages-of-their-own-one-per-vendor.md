# 0090. The vendor libraries are packages of their own, one per vendor

- Status: Accepted (by the owner, 2026-12-22)
- Date: 2026-12-22
- Amends: [0043](0043-bundle-zwo-sdk-libraries.md) (where the bundled libraries travel; the licence handling, the pins, the loader order and the ToupTek and QHY decisions stand), [0055](0055-qhy-cameras-filter-wheels-and-focuser.md) (the firmware's package)

## Context

The vendors' closed-source libraries (ZWO's four, ToupTek's, QHY's with 111 firmware files, Player One's filter wheel) were inside the `skyctl` package. They change on the vendors' schedules, not ours: a new ASI camera needs a new `libASICamera2`, and until now that meant a new app release for every box, and a new library could not reach a box without the app's other changes (the Sun product in the field is the reason a person updates rarely). The colour pictures had the same problem and became a package of their own ([ADR 0089](0089-the-colour-sky-picture-is-a-package-of-its-own.md)); the owner asked for the same for the libraries.

## Decision

1. **One package per vendor**, `Architecture` per CPU (the libraries are native; the apt repository already has an `arm64` and an `amd64` index):

   | Package | Files in `/opt/skyctl/lib/` | Docs in `/usr/share/doc/<package>/` |
   |---|---|---|
   | `skyctl-driver-zwo` | `libASICamera2.so`, `libEFWFilter.so`, `libEAFFocuser.so`, `libCAA.so` | `LICENSE-ZWO-SDK.txt` (MIT), `vendor-zwo-README.md` |
   | `skyctl-driver-toupcam` | `libtoupcam.so` | `NOTICE-TOUPTEK-SDK.txt` (the acknowledgement ToupTek's support asked for) |
   | `skyctl-driver-qhy` | `libqhyccd.so`, `qhy-firmware/` | `NOTICE-QHY-SDK.txt` |
   | `skyctl-driver-playerone` | `libPlayerOnePW.so` (the filter wheel) | `LICENSE-PLAYERONE-SDK.txt` |

   Each package also has `copyright` (Debian format: the packaging is MIT, the library is the vendor's, with the licence or acknowledgement as recorded in the manifest) and `opt/skyctl/lib/<vendor>.sdk-version`, one line with the SDK version. **Player One's camera library stays in the app**: it is not a dlopen'd file but is linked in through the `playerone-sdk-sys` crate (ADR 0006) and is built against its ABI with the app, so it cannot move independently. Nothing else is bundled; no loader or path changes (`skyctl_core::vendorlib`: `SKYCTL_*_LIB`, then the bundled copy, then the system, never reordered).
2. **The app depends on them.** `skyctl` has `Depends: skyctl-driver-<vendor> (>= <package_min>)` for each, where `package_min` is in `vendor/sdk-manifest.json` (`packages[]`): the first version of the package whose library the app's code needs (the SDK version the code was written against, with revision 1). A routine library update does not touch it; the pull request that starts using a newer SDK raises it. There is no upper bound: the vendors' C ABIs are stable across the versions we have seen, and a break is a code change that raises `package_min` and the loader checks in `sdkcheck.rs`. `scripts/build-deb.sh` fails when `crates/server/Cargo.toml` and the manifest disagree.
3. **Versioning.** A driver package's version is the SDK version of its primary file (`packages[].primary`: ZWO's camera library, ToupTek's, QHY's, Player One's) plus `-<package_revision>`: `1.42-1`, `60.33015.20261024-1`, `26.07.28-1`, `1.2.3-1`. These sort correctly in dpkg (numbers, dots). A new SDK version of the primary restarts the revision at 1; another file of the package that changes (ZWO's filter wheel library alone, say) or a packaging fix raises the revision (`scripts/update-vendor-sdks.sh` does it when it rewrites the manifest), so apt sees a newer package. A package is rebuilt, and published, only when the manifest's pins for its files change; an app release never rebuilds a new version of one.
4. **The upgrade from 0.30.0** is the standard recipe: each driver package has `Replaces: skyctl (<< 0.30.1)` and `Breaks: skyctl (<< 0.30.1)` (0.30.0 and everything before it hold the files; the next release does not), the same constant as the colour package (`REPLACES_BELOW` in `scripts/build-colour-deb.py`). CI installs a stand-in of the 0.30.0 package that owns a file at every moved path, refuses each package alone, and then installs the new app with the four drivers and the colour package in one command in Debian 12 and Ubuntu 22.04 and 24.04.
5. **Hosting.** Each vendor's packages are assets of a release of its own, tag `driver-<vendor>-<version>` (`driver-zwo-1.42-1`), holding the arm64 and the amd64 file (`skyctl-driver-zwo_1.42-1_arm64.deb`), created by `release.yml` **only when its tag does not exist**, as for the colour package. The apt index collects them into `pool/main/<arch>/`. **One Cloudflare rule covers every driver package** (`https://apt.skyctl.app/pool/main/*/skyctl-driver-*_*_*.deb` to `https://github.com/skyctl-space/skyctl/releases/download/driver-${2}-${3}/skyctl-driver-${2}_${3}_${4}.deb`, full text in `docs/project/apt-repository.md` and `packaging/apt-pool-redirects.json`): the names have no `_` inside a capture, so the wildcards cannot split differently. `scripts/test-apt-pool-redirects.sh` replays the names the build scripts make against the rules, and the Site workflow replays every `Filename` of the real `Packages` files and checks that its release asset exists before publishing.
6. **What the app says.** The acknowledgement of ToupTek's SDK and its version (Settings > Help and records > Version and acknowledgements, `status.toupcam_sdk`) is unchanged and still never to be removed: the version shown is the loaded library's own once it is loaded; before that it is read from `/opt/skyctl/lib/toupcam.sdk-version`, which the driver package installs, and only without that file from the manifest compiled into the app (so a driver package updated alone shows its own version, not the app's). The notices and licences live in `/usr/share/doc/skyctl-driver-<vendor>/` (the text under About says so); `NOTICE.md` stays in the app. The messages for a missing library name the package to reinstall.
7. **Local builds.** `scripts/build-deb.sh` makes the app, the four driver packages and the colour package into `dist/`, and `scripts/pi-deploy.sh` and the hot-patch procedure install them in ONE `apt-get install ./app.deb ./driver.deb ...` (only the ones the Pi lacks at that version are copied). A local app's version base is never below the first release that has the split (`0.30.1`; `Cargo.toml` on main can be older than the last release), so the drivers' `Breaks: skyctl (<< 0.30.1)` accepts it.

## Alternatives considered

- **One package for all vendors** (`skyctl-drivers`): a ToupTek update would reship ZWO's and QHY's 18 MB; the owner asked for independent updates.
- **A package per library** (ZWO's four separately): the four have one vendor, one licence and one release train; four packages would only add rules for the same thing.
- **`Recommends` for the drivers**: a box without them would have an app that lists no camera and says the SDK is missing; a box with a camera and no library is a failure, not a choice. A box that really wants none can remove the packages with `dpkg --remove --force-depends`; the app tolerates it.
- **An upper bound `<< <next major SDK>`** on each `Depends`: nobody knows the next vendor break; a guessed one would hold back a good update. A break raises `package_min` instead.
- **Version = the app's version**: would make every app release a new driver package and every download 18 MB again.

## Consequences

- Sizes of the arm64 packages as built (2026-12-22): the app 22.3 MB without the libraries, the drivers 1.6 MB (ZWO), 10.6 MB (ToupTek), 6.2 MB (QHY with its 111 firmware files) and 45 KB (Player One), the colour package 83.4 MB. An app update no longer downloads the libraries (18.5 MB) and a library update downloads only that vendor's package.
- Four more releases (`driver-*`) are created by the first release after this change, and four more `Filename` families are in the index.
- A box that installs a downloaded `skyctl_*.deb` by hand without the repository needs the driver packages from their releases (Updating says how: one `apt install` with every file).
- ADR 0043's removal path for QHY and the ToupTek acknowledgement are shorter and clearer: remove the package, and the app says so.
