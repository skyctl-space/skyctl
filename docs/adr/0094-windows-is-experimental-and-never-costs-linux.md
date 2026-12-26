# 0094. Windows and macOS are experimental and never cost Linux anything

- Status: Accepted (stages 1 and 2 are built: recording and stacking checked on a Windows runner with the simulators; nothing has been run on a Windows computer with a device)
- Date: 2026-12-24
- Related: [0017](0017-no-updater.md), [0068](0068-the-engine-is-split-by-moves-first.md), the plan and the inventory in [windows-support-proposal-2026-12-24.md](../project/windows-support-proposal-2026-12-24.md)

## Context

SkyCtl is developed and tested on Linux: a Raspberry Pi and x86-64 Linux computers. People with a Windows PC at the telescope want to use it, first for the planetary workflow. Nobody on the project runs Windows at a telescope. A volunteer with a Sky-Watcher EQ6 and a Celestron NexStar 6SE will try it (SkyCtl has no driver for the NexStar).

## Decision

1. **Experimental, with no promise of feature parity or of testing**, unless a contributor takes that on.
2. **Linux is not made worse to make Windows easier.** A change to Linux behaviour for Windows' sake needs the owner's explicit approval. Shared code may gain a platform type or a `cfg` branch when Linux behaves as before.
3. **Windows-specific parts get equivalent Windows components**, held to the Linux ones by tests of behaviour. Until a component exists, its stand-in says the feature is not available; it never falls through to a fallback written for another system when that would look like it worked.
4. **A Windows problem never holds up a Linux pull request or release.** The Windows checks are a workflow of their own ([`windows.yml`](../../.github/workflows/windows.yml)), outside `CI passed`: a cross-check on a Linux runner for a change to Rust; a Windows runner nightly, on a pull request with the label `windows` or that changes the Windows files, and at tags.
5. **Built by cross-compiling** for `x86_64-pc-windows-gnu` with zig (`scripts/build-windows.sh`), on a developer's Mac as in CI. It needs no Microsoft SDK and accepts no licence; vendor libraries are loaded at run time. Problems are reproduced locally as far as they can be, not by pushing to CI.
6. **What Windows does itself is left to Windows** (network, clock, power, drives): the box is a PC or laptop that someone sits at, not a headless one.
7. **Distributed unsigned**; no code-signing certificate is bought. An updater, if the Windows app gets one, uses its own update key and never installs during a recording.
8. **Hardware checks wait for a volunteer.** The first path is a Sky-Watcher EQ6 over a serial (`COM`) port.
9. **Player One cameras load the maker's DLL at run time on Windows** (amended 2026-12-24; before that they were off): the wrapper crate (`playerone-sdk-sys`) does not build there, so `crates/camera/src/playerone_dll.rs` does what the Linux driver does over `PlayerOneCamera.dll`, tested against a fake library. Linux keeps the wrapper crate.
10. **The Windows installer carries every camera maker's library** (owner, 2026-12-24: ZWO, Player One, ToupTek, QHY and SVBONY; [ADR 0043](0043-bundle-zwo-sdk-libraries.md), addendum, says where each comes from and what is known about its licence). No camera has been tried with any of them.

## Amendment (2026-12-25): macOS, under the same rules

The owner approved the [macOS plan](../project/macos-support-proposal-2026-12-25.md). Points 1 to 4, 6, 7 and 8 hold for macOS as written, with macOS's own parts:

- **Its components** are `crates/server/src/platform/macos/`; the shared-code changes are M1 to M9 of the plan. A system that is neither Linux, Windows nor macOS gets "not available", never a development fallback.
- **Its checks** are a workflow of their own (`.github/workflows/macos.yml`), outside `CI passed`, on a macOS runner, **for releases only** (a release tag or a run by hand; the owner, 2026-12-25: macOS runners are scarce). The repository variable `MAC_RUNNER` can name a self-hosted Mac instead of GitHub's. A Linux runner cannot type-check a macOS build, so a change that breaks it shows at the next release unless somebody builds on a Mac or runs the workflow by hand. Built natively (point 5 is for Windows).
- **Apple silicon only, macOS 15 or newer** (what ZWO's and QHY's camera libraries need). ZWO's EAF library needs macOS 27: on older Macs the focuser says so.
- **Signed ad hoc, not notarized**, for now (no Apple developer account): the first open needs *Open Anyway* in System Settings, and macOS may ask for its permissions again after an update.
- **The stacker** is a child of the server, which ends with the server (a pipe) and ends itself over the service's memory limit, counting what it allocated: macOS has neither `MemoryMax` nor job objects.
- **The vendor libraries** are loaded at run time from the `lib` folder beside the server, the Player One camera's too.

## Alternatives considered

- **Windows jobs inside `ci.yml` and `CI passed`** - every Linux pull request would wait for, and could be stopped by, a platform that is not promised.
- **The MSVC target from the Mac (`cargo-xwin`)** - it downloads Microsoft's CRT and SDK under Microsoft's licence; kept for later, only if the GNU target shows a problem.
- **Refusing Windows** - the port is mostly small components, and the Rust code already compiles.

## Consequences

- A change that breaks the Windows build shows as a red, non-blocking check; somebody has to look at it.
- Contributors write `cfg(windows)` branches or stand-ins when they add a Unix-only call to shared code, or the cross-check turns red.
- Compiling and linking say little about behaviour: a serial port's deadline (ADR 0052) is unproven on Windows until the volunteer pulls a cable.

## Note (2026-12-25): no "Experimental" label

The owner dropped the "Experimental" label for both the Windows and the macOS app (app and installer text, asset file names, workflows, guide). The decision above is otherwise unchanged: no promise of parity or testing, Linux never pays for them, and their checks block nothing. This file keeps its name and title so that links to it hold.
