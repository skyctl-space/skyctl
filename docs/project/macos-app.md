# The macOS app

The Tauri shell of `desktop/shell/` around the server and the stacker, as on Windows ([windows-app.md](windows-app.md)), for Apple silicon Macs with macOS 15 or newer ([ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md), [the plan](macos-support-proposal-2026-12-25.md)). What a person does with it is in [SkyCtl on macOS](../guide/macos.md).

## What is in the bundle

| In `SkyCtl.app/Contents` | What |
|---|---|
| `MacOS/SkyCtl` | the shell: window, menu bar icon, one instance, updates |
| `MacOS/skyctl-server`, `MacOS/skyctl-stack` | the server and the stacker it runs |
| `Resources/lib/` | the makers' libraries, `libusb`, QHY's firmware (`vendor/macos-libs.json`, [ADR 0043](../adr/0043-bundle-zwo-sdk-libraries.md)); `vendorlib` looks there when the program is in `Contents/MacOS` (code signing refuses data files under `MacOS`) |
| `Resources/web`, `Resources/sky`, `Resources/notices` | the web page, the sky map's base data, the licence texts |

`tauri.macos.conf.json` is merged over `tauri.conf.json` on a Mac; `Info.plist` adds the texts of macOS's permission questions and turns App Nap off.

## Build

On an Apple silicon Mac, with Rust, Node and the Command Line Tools: `scripts/build-macos-app.sh` (the `.app`), or `--bundles app,dmg` (also the disk image). A local build needs no Apple developer account: it is signed ad hoc. The release is signed with the project's Developer ID and notarized (see below).

The disk image's window (660 x 400, the app on the left, Applications on the right, a line under them that says where to find help) is not made by Tauri's bundler, which asks the Finder to arrange it and cannot be relied on on a CI runner: `scripts/make-macos-dmg.sh` runs `dmgbuild` (pinned by hash in `scripts/macos-dmg-requirements.txt`), which writes the window's settings itself. The layout is `bundle.macOS.dmg` in `desktop/shell/tauri.macos.conf.json`, the pictures are `desktop/shell/dmg/background.png` and `background@2x.png` (joined into one two-resolution TIFF), rendered from their source `desktop/shell/dmg/background.svg` by `node desktop/shell/dmg/render.mjs` on a Mac (with `web/`'s Playwright installed): change the SVG, render, and commit the three together. Finder draws the icons' names in black over a picture, in both appearances, so the background has a light pill under each name: moving an icon means moving its pill. It needs Python 3.10 or newer (`PYTHON=/opt/homebrew/bin/python3` where `python3` is older). A run of the workflow without a tag uploads screenshots of the opened window (`macos-dmg-window`).

## Releases

The macOS workflows run for releases only (macOS runners are scarce). `.github/workflows/macos-app.yml` runs after the Release workflow (or by hand), installs the `.dmg` on a macOS runner and checks it (`scripts/macos-app-check.sh`), and attaches `SkyCtl-macOS-experimental_<version>_arm64.dmg` to the release. With the update key (the same `TAURI_SIGNING_PRIVATE_KEY` and `SKYCTL_UPDATER_PUBKEY` as the Windows app) it also attaches the `.app.tar.gz`, its signature and `latest-macos.json`. A failure there never blocks the Linux or Windows release.

## A self-hosted Mac as the runner

The repository variable `MAC_RUNNER` (for example `self-hosted`) sends the macOS jobs to that runner; unset, they use GitHub's `macos-latest`. On a runner that is not GitHub's the app is built and its signature checked but not installed or started (the check would delete that account's SkyCtl settings and recordings), so those checks do not happen for that release. Such a Mac needs the Rust toolchain, Node and the Command Line Tools. This repository is public: a self-hosted runner can be asked to run code from a pull request by any workflow that names it, so require approval for fork workflows and remove the runner after the release.

## What the runner cannot check

Gatekeeper on a downloaded file, macOS's permission questions, the menu bar menu and a real update are checked by a person on a Mac ([hardware checklist](hardware-checklist.md)). Whether macOS asks for its permissions again after an update (a Developer ID signature keeps the app's identity, so it should not; an ad-hoc signed one did) is one of them.

## Signing and notarizing

The release is signed with the Developer ID (organization secrets), hardened runtime and a timestamp, notarized and stapled; a build without the Apple secrets (a fork, a local build) is signed ad hoc as above. The steps for the owner, what is signed, the entitlements and what may still fail are in [releasing-macos-signing.md](../releasing-macos-signing.md).
