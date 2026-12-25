# A Windows (or macOS) port: notes, not a plan

**Status: not planned.** The project has no Windows hardware to test on, and a port means refactoring core blocks (the frame ring, the service split), which risks regressions on the platforms that work (a Raspberry Pi and an x86-64 Linux computer). These are the notes from the assessment of 2026-12-11, for someone who really wants to do it. Anyone who does should talk to us first (open an issue); a port has to keep the Linux builds exactly as they are.

## What carries over

- About 48,000 lines of Rust that do not depend on the operating system: the web server (axum), the tracking and guiding, the Sun model, the file formats (SER, FITS), the stacker's maths, the drivers' protocols (ZWO, iOptron, OnStep, Sky-Watcher serial; the Bluetooth link) and the whole web UI.
- The vendor SDKs have Windows versions (DLLs): ZWO (ASI camera, EFW, EAF, CAA), Player One, ToupTek. The loader (`skyctl_core::vendorlib`, `libloading`) is portable; it would look for `.dll` names. Vendored libraries live in a GitHub release and a manifest ([ADR 0043](../adr/0043-bundle-zwo-sdk-libraries.md)); the Windows files would be added the same way (ZWO's licence permits redistribution; check Player One's and ToupTek's, ToupTek's SDK has no licence text).

## What is Linux-specific

| Area | Where | What a port needs |
|---|---|---|
| Recorder to stacker handoff | `crates/ring` (shared memory and Unix sockets), two systemd services | **The largest piece.** Windows file mappings and named pipes, or one process with the stacker as a thread or a child process. |
| Service control | about 20 `systemctl` calls (stacker start/stop, restart, power off, diagnostics) | A service manager abstraction: a Windows service, or a child-process supervisor. |
| System information | about 26 `/proc` reads (memory, load), 11 `/sys` reads (USB, power) | Windows APIs (memory status, performance counters, USB enumeration). |
| Low-level calls | `libc` / `nix` in 12 files: priorities, direct I/O, `fadvise`, memory locking | Windows equivalents (`SetPriorityClass`, `FILE_FLAG_NO_BUFFERING`, `VirtualLock`). |
| Storage | mount points, USB drive detection, the internal disk and its reserve (`storage.rs`) | Drive letters and volume APIs. |
| Awake lock | logind over D-Bus (`zbus`) | `SetThreadExecutionState`. |
| Serial and USB identity | `/dev/serial/by-id`, `lsusb`-style checks (`sdkcheck.rs`, `power.rs`) | COM port names, a Windows USB enumeration. |
| Packaging and install | a `.deb`, systemd units, udev rules, polkit rules, `postinst` | An installer (MSI or similar), a service, a firewall rule, `%ProgramData%` paths. |
| Pi-only features | USB current limit, `vcgencmd` readings | They already report nothing when absent; check each. |

## What code alone does not solve

- **Vendor drivers:** on Windows the camera needs the maker's driver installed (ZWO's ASI driver, Player One's) before the DLL sees it. The "nothing to install" goal of ADR 0043 does not carry over.
- **Capture reliability:** Linux gives the recorder priority over the stacker (nice, CPU weights, core pinning, memory limits through systemd). Windows needs process priorities and job objects, and an update or a virus scan can stall a capture. No promise on dropped frames without testing on the machine.
- **Testing:** the hardware checks (cameras, mounts, wheel, rotator) need a Windows computer with the devices. CI can build and run unit tests on a Windows runner (`windows-latest`, MSVC); it cannot run the devices.

## Size

With agents, about 3 to 5 weeks of calendar time:

1. A working build (1 to 2 weeks): compile on Windows, the stacker in the same process, the DLLs loaded, serial mounts, a plain zip with no installer.
2. A real product (2 to 3 weeks): the ring or its replacement, a service and an installer, storage and drive handling, power and awake behaviour, diagnostics, documentation.

A first useful step costs little: a `windows-latest` job in CI (build only, allowed to fail) listing what does not compile.

## macOS

**Superseded** by the checked inventory and staged plan in [macos-support-proposal-2026-12-25.md](macos-support-proposal-2026-12-25.md). The note of 2026-12-11:

Much of the code is already POSIX (the ring, `libc`, Unix sockets), so a macOS port is roughly half the work of Windows; vendor SDKs for the Mac exist (ZWO, Player One, ToupTek), and the vendored ZWO download already carries the macOS files. The service split (launchd instead of systemd), the awake lock (IOKit) and the packaging (a `.pkg` or Homebrew) are the new parts. The same warning applies: no Mac hardware is used for testing here except the development machine, which has no cameras.
