# macOS support: inventory and staged plan (proposal, 2026-12-25)

**Status: proposal, not approved.** Nothing here is built. It does for macOS what [windows-support-proposal-2026-12-24.md](windows-support-proposal-2026-12-24.md) did for Windows, and it reuses what the Windows work built: the policy of [ADR 0094](../adr/0094-windows-is-experimental-and-never-costs-linux.md), the `crates/server/src/platform/` pattern, the Tauri shell in `windows/shell/`, the "greyed with the reason" switches in the page, and the lessons of the [first Windows hardware trial](2026-12-25-windows-first-hardware-trial.md). It replaces the macOS paragraph of [windows-and-macos-port.md](windows-and-macos-port.md) (2026-12-11), which guessed "roughly half the work of Windows" without checking.

The constraints are the Windows ones, applied to macOS:

- **Experimental**, with no promise of feature parity or testing unless someone takes it on.
- **Linux is never made worse** to make macOS easier, unless the owner approves explicitly. Every change to shared code is listed in section 2 so it can be approved or refused one by one.
- **Equivalent components** for the macOS-specific parts, held to the Linux ones by behaviour-parity tests (the conformance suites of the Windows plan, run on a third system).
- **The planetary interface first.** What macOS does not have yet is greyed with its reason, never hidden and never faked.
- **The machine is a Mac laptop or desktop that someone sits at.** SkyCtl does not manage its network, name, clock or power settings: macOS does.
- **A menu-bar app with in-app updates** (the Tauri shell, as on Windows, where it is a tray app).
- **Build locally where it really works** (here it does: the owner's Mac is the target platform), and let CI runners check.

Read against `origin/main` at `2f0a27ae` (0.36.0).

## 0. What was actually checked (2026-12-25, on an Apple silicon Mac, simulators only)

No camera, mount, drive or other device was connected or operated. Every command below ran in a scratch worktree on the external disk.

| Check | Result |
|---|---|
| `cargo build --release -p skyctl-server -p skyctl-stack` for `aarch64-apple-darwin` with every vendor feature (`asi,eaf,efw,caa,playerone,playerone-wheel,toupcam,qhy,svbony,ble`) | **Builds** (1 min 34 s with a warm cache), 71 warnings, almost all dead code behind `cfg(target_os = "linux")`. |
| Starting that binary | **Fails at once** with the `playerone` feature: `dyld: Library not loaded: libPlayerOneCamera.3.dylib`. The `playerone-sdk-sys` 0.1.1 crate ships a universal `libPlayerOneCamera.dylib` whose install name is the bare `libPlayerOneCamera.3.dylib` (no `@rpath/`), so the `@executable_path` rpath that `crates/server/build.rs` adds is never used, even with the file beside the binary. That copy is also **version 3.7.0**, older than the 3.11.0 the Windows app ships. Without `playerone` the binary starts. |
| `scripts/smoke.sh` against it (simulated camera and mount) | With the data folder on the external disk the script **fails**: "storage not available: `<folder>` does not exist". The macOS development fallback in `storage.rs` treats every entry of `/Volumes` as a removable drive, and a drive's folder is never created (the rule that protects an unplugged drive), so a folder on any external disk, or one the script has just deleted, is refused. A test-only workaround already exists for this (`storage.rs:294-297`). With the folder made beforehand, the **whole smoke test passes**: live view, tracking the simulated Sun, single frame, a 30-frame sequence, 3 scheduled bursts through the RAM buffer and the writer thread, a PNG burst, flats, files, preview. The simulated guiding calibration did not finish inside the script's time (not looked into; the script does not fail on it). |
| What the server says about itself on macOS today | `status.platform` is already `"macos"` (`status.rs:1532`, `std::env::consts::OS`), but the page only knows `"windows"`, so on a Mac it shows the **Linux box's** controls: Wi-Fi, host name, clock, power off, eject, diagnostics. They fail when pressed (no NetworkManager, D-Bus, systemd or udisks). Memory: every field `null`. Thread priorities: "set on Linux only". Keep awake: never held. Mount ports: `[]` (it reads `/dev/serial/by-id`). Stacker: not started (the watchdog needs a `skyctl-stack.service` unit). Time zone: **read correctly** from `/etc/localtime`. Avahi: absent, logged once, the server carries on. |
| `cargo test` of `skyctl-ring`, `-capture`, `-stack`, `-core`, `-mount`, `-camera` (default features) | **All pass** (about 370 tests). The ring's create, attach and hand-over over a Unix socket with `SCM_RIGHTS` work on macOS as they are. The whole workspace was not run. |
| `cargo check` of the Windows Tauri shell (`windows/shell`) on the Mac | Tauri 2 and every plugin compile for `aarch64-apple-darwin`; the build stops only because the sidecar binaries were not staged (`stage/bin/skyctl-server-aarch64-apple-darwin` missing). The shell already has a non-Windows process path (`server.rs:268`, `ps` and `kill -INT`) and already chooses the macOS autostart launcher (`MacosLauncher::LaunchAgent`). |
| `cargo build --release --target x86_64-apple-darwin` (Intel Macs) from the Apple silicon Mac, same features without `playerone` | **Builds** in 87 s with the rustup target and the Command Line Tools' SDK (no zig, no other toolchain), and **starts under Rosetta 2**: it answers `/api/status` with `platform: "macos"`. Nothing else was tried on it. |
| Vendor libraries | Read from the SDK archives already on the external disk (ZWO EFW, EAF, CAA) and from INDI's `indi-3rdparty` repository at commit `683fe3e7` (file headers, `otool -L`, minimum macOS version). None was loaded. Section 1.1. |

**What this shows:** macOS is closer than Windows was. The ring, the Unix-socket hand-over, serial I/O on file descriptors, `libc`, the time zone and the Tauri shell already work or compile. What is missing is the same kind of thing as on Windows: Linux-only actions that quietly do nothing on a Mac (systemd, `/proc`, `/sys`, D-Bus, `/dev/serial/by-id`, logind), plus three macOS-specific traps found here: the Player One link, the `/Volumes` storage fallback and the vendor libraries' need for `libusb`.

## 1. Inventory of the platform-specific parts

As in the Windows plan: **Build** a macOS component, **Use** unchanged, **Off** (greyed with its reason), or **macOS** (left to macOS, because a person sits at the machine). **Reuse** means a Windows-era piece that serves macOS with a small change. Effort is agent-assisted calendar time.

### 1.0 Not headless: what is left to macOS itself

Same split as Windows (its section 1.0), with macOS's own places named in the reason:

| Area | macOS version 1 | Reason text (gist) |
|---|---|---|
| Wi-Fi, hotspot | **macOS** (System Settings > Wi-Fi; Internet Sharing if wanted) | "macOS manages this Mac's network" |
| Computer name | **macOS** (System Settings > General > Sharing; renaming needs an administrator) | "Rename the Mac in System Settings" |
| Clock and time zone | **macOS**; the box only reads the zone (works today) | "macOS sets this Mac's clock and time zone" |
| Keep awake while recording | **Build** (`IOPMAssertionCreateWithName`, `PreventUserIdleSystemSleep`). A MacBook whose lid is closed still sleeps unless it runs in clamshell mode (power and an external display); the guide says so | n/a |
| Power off at the end, low-battery stop | **Off** in version 1, as on Windows (the battery *can* be read with `IOPSCopyPowerSourcesInfo`: a cheap later addition, since most of these Macs are laptops) | "Not available on macOS: use the Mac's battery settings" |
| Drives | macOS mounts them. **Eject: Build** (unlike Windows version 1 it is cheap: `diskutil eject`, or `DADiskUnmount` + `DADiskEject`, needs no administrator for a drive the person mounted) | n/a |
| Running in the background | The menu-bar app (stage 3); before it, a terminal | n/a |
| First run and pairing | **Use**: the page in the app's window or a browser on the Mac; a phone may pair over the LAN | n/a |
| Lost password | **Use**: `--reset-password` "in Terminal", a new message key (as Windows got one) | n/a |
| Remote access, Secure address | **Off** in version 1 | "Not available on macOS yet" |
| Diagnostics | **Reuse** `crates/windiag` (plain `std`, already scrubbed and tested on every system); the zip adds SkyCtl's own crash reports from `~/Library/Logs/DiagnosticReports` | n/a |

### 1.1 Devices: vendor SDKs and transports

All drivers except the Player One camera load their library at run time through `skyctl_core::vendorlib`, and the macOS file names are already in the lists (`asi.rs:243`, `efw.rs:100`, `eaf.rs:151`, `caa.rs:126`, `toupcam.rs:319`, `qhy.rs:346`, `svbony.rs:273`). What exists for macOS:

| Vendor library | macOS file, architectures, minimum macOS | Where it comes from | Licence: may we redistribute it? |
|---|---|---|---|
| ZWO ASI camera (SDK 1.42) | ZWO's archive `ASI_linux_mac_SDK_V1.42`, the same download the Linux package is built from ([vendor/zwo/README.md](../../vendor/zwo/README.md)); its mac folders were not unpacked for this review. INDI ships 1.41 as thin `mac_arm64` and `mac_x64` files; the arm64 one needs **macOS 15** and **`@rpath/libusb-1.0.0.dylib`** | ZWO's developer downloads at <https://www.zwoastro.com/software/> (the Product SDK page lists only the Windows builds today); no form, no click-through | **Yes**: MIT ("to use, copy, modify, merge, publish, distribute"; `vendor/zwo/LICENSE-ZWO-SDK.txt`, the same text in every ZWO SDK) |
| ZWO EFW (1.8.6) | `Mac_arm64/libEFWFilter.dylib.1.8.6` thin arm64, macOS 11; `Mac_x64` i386 + x86-64, macOS 10.12. Only system frameworks (IOKit, CoreFoundation, Cocoa, AppKit, libc++) | `EFW_Linux_macOS_SDK_V1.8.6.tar.bz2`, same page (checked in the copy on the external disk) | Yes, MIT |
| ZWO EAF (1.8.5) | `Mac_arm64/libEAFFocuser.dylib.1.8.5` thin arm64 with **minimum macOS 27.0** (it will not load on macOS 26 or older); `Mac_x64` x86-64, macOS 10.15. Links **CoreBluetooth** (ZWO's EAF has a Bluetooth mode), Foundation and AppKit | `EAF_Linux_macOS_SDK_V1.8.5.tar.bz2`, same page (checked) | Yes, MIT |
| ZWO CAA (1.6.1) | `Mac_arm64/libCAA.dylib.1.6.1` thin arm64, macOS 11; `Mac_x64` i386 + x86-64, macOS 10.12. The name `libCAA.dylib` matches our list (INDI renames it `libCAARotator`) | `CAA_Linux_macOS_SDK_V1.6.1.tar.bz2`, same page (checked) | Yes, MIT |
| Player One camera (3.11.0) and filter wheel (1.2.3) | `PlayerOne_Camera_SDK_MacOS_V3.11.0.tar.gz`, `PlayerOne_FilterWheel_SDK_MacOS_V1.2.3.tar.gz`. INDI's copies of both are **universal** (x86-64 + arm64), macOS 11; the camera library needs `@rpath/libusb-1.0.0.dylib` | Player One's software page <https://player-one-astronomy.com/service/software/>, direct links, no click-through | **Yes**: "You can use our company's products and this SDK to develop any products without any restrictions", notice kept (`vendor/playerone/LICENSE-PLAYERONE-SDK.txt`; check that the macOS tarball carries the same `license.txt`) |
| ToupTek (60.33015) | INDI's `libtoupcam/mac/libtoupcam.bin`, **universal**, macOS 11, system frameworks only (no libusb) | INDI `indi-3rdparty` (as for Linux). ToupTek's own download page was not reachable in this review; PHD2 builds its Mac version from ToupTek's `toupcamsdk.zip` | ToupTek support's written reply of 2026-12-14 ("no licence required; acknowledge the SDK and its version") was given for "the SDK"; **ask** whether it covers the macOS library, as was planned for Windows |
| QHY | INDI's `mac_arm64` and `mac_x64` `libqhyccd` **26.12.20** (newer than the 26.07.28 on Linux), thin, arm64 needs **macOS 15**, needs `libusb`. QHY's own download page lists **no macOS SDK** (only `sdk_WinMix_20.06.26`, checked today) | INDI only | **No licence text from QHY anywhere** (ADR 0055); same risk as Linux and Windows. The firmware upload already calls the library's `OSXInitQHYCCDFirmware`, which is the macOS function by name |
| SVBONY (1.13.4) | INDI's `libSVBCameraSDK_mac64.bin`, **universal**, macOS 14, needs `libusb` (INDI's note: "from lib/all of the macOS SDK") | INDI only. SVBONY's own download asks for an e-mail address: **not used** | **No licence from SVBONY** (ADR 0043, addendum); same risk as elsewhere |
| `libusb-1.0` | Four of the camera libraries above load `@rpath/libusb-1.0.0.dylib`: the Mac has no system copy. **SkyCtl would have to ship one** | Built by the project from libusb's source release (arm64, and x86-64 if Intel is supported) on a macOS runner, pinned by version and hash like the others | LGPL-2.1: shipping it as a separate, replaceable `.dylib` with its licence text and a pointer to the exact source is allowed. A new kind of obligation for the project (the Linux package takes libusb from Debian) |

No click-through licence was accepted and no download behind a form or a log-in was used for this review. The libraries were not loaded or run.

**Two things the vendor libraries force on macOS:**

1. **Where they live.** In an app bundle, dynamic libraries belong in `Contents/Frameworks` (code in `Contents/Resources` is refused by code signing and notarization). `vendorlib` today looks in `lib/` beside the binary, then `/opt/skyctl/lib`, then the system. On macOS the bundled location becomes `../Frameworks` relative to the server binary; the order (override, bundled, system) does not change. Change M3.
2. **The Bluetooth usage string.** Because the EAF library links CoreBluetooth, macOS may ask for Bluetooth permission when it is loaded, and a process that uses CoreBluetooth without `NSBluetoothAlwaysUsageDescription` in its app's `Info.plist` is killed by the system. The shell's `Info.plist` carries that key from stage 1 (unverified whether merely loading the library triggers it; to check on the Mac without an EAF).

| Part | Evidence | Plan | Effort |
|---|---|---|---|
| ZWO camera, EFW, EAF, CAA | name lists exist | **Use** with the bundled path (M3). No maker driver to install on macOS: these SDKs talk to USB through IOKit or libusb (a real advantage over Windows, where ZWO's WinUSB driver comes first). The EAF needs macOS 27 on Apple silicon: the reason under its control says so on older systems | 1 day |
| Player One camera | `camera/src/playerone.rs` through `playerone-sdk-sys` (link time); `camera/src/playerone_dll.rs` is the Windows run-time loader, tested against a fake library | **Reuse** `playerone_dll.rs` on macOS (it loads `libPlayerOneCamera.dylib` at run time like every other maker), so the server has no link-time vendor dependency, uses 3.11.0 like Windows, and starts without it. Linux keeps the crate. Parity: the existing fake-library tests | 1-2 days |
| Player One wheel, ToupTek, QHY, SVBONY | name lists exist | **Use** with the bundled path; libusb shipped beside them | 1 day + libusb build |
| Serial mounts and accessories | `core/src/serial.rs` (unix, non-blocking fd: the same path as Linux); `api.rs:1989` (`/dev/serial/by-id`); CH340 searches `gemini.rs`, `qfocuser.rs` | **Build** the port list with `serialport::available_ports()` (IOKit: USB VID, PID and serial number; no libudev), listing `/dev/cu.*` and **never `/dev/tty.*`** (opening a `tty.` device waits for a carrier signal), and find a re-plugged device again by its USB serial. Same `{path,label}` answer as Linux. Drivers: CDC-ACM devices (the ZWO AM mounts, OnStep boards) and FTDI need none; Prolific and some CH34x adapters need the maker's DriverKit driver, which the person approves in System Settings (**unverified** per adapter). Parity: the protocol drivers' mock-I/O tests run on macOS as they are; the ADR 0052 deadline is likelier to hold than on Windows (same `poll` path as Linux) but still needs one cable pulled mid-command | 2-3 days |
| ZWO mount over Bluetooth | `mount/src/ble.rs` (`trait Gatt`), BlueZ over zbus | **Off** in version 1 ("Bluetooth mounts are not supported on macOS yet: connect the mount by USB"). Later **Build** a CoreBluetooth `Gatt` (the `btleplug` crate, MIT/Apache-2.0, supports macOS). Two differences from Linux to design for: macOS never shows a device's Bluetooth address (CoreBluetooth gives a per-Mac identifier instead), so a mount remembered on a Pi is not recognised by its address; and the Bluetooth permission prompt. Parity: the `Zwo<P>` tests over a fake `Gatt` | 1 week, later |
| Driver missing, USB speed, USB trouble | `sdkcheck.rs` (`/sys/bus/usb`), `status.usb_trouble` | **Off** in version 1: macOS needs no maker driver, so the main Windows failure does not exist. USB speed later from the IOKit registry. `usbfs_memory_mb` has no macOS counterpart and none is needed | 0 |

### 1.2 The recorder, the stacker and the frame ring

| Part | macOS today | Plan | Effort |
|---|---|---|---|
| Shared memory (`ring/src/map.rs`) | The non-Linux branch is an **unlinked temporary file** in `$TMPDIR`: it works (tests pass) but the frames are backed by the system disk, written back by the kernel, and compete with the recording for the SSD | **Build** `create_fd` for macOS with `shm_open` + `shm_unlink` at once + `ftruncate` + `mmap(MAP_SHARED)`: memory-backed, still an fd, so `ipc.rs` and `SCM_RIGHTS` stay **unchanged**. To check in the conformance suite: the largest size macOS allows (a ring of several GB), and that `ftruncate` is called once only (macOS refuses a second resize of a shm object). `MADV_REMOVE` has no equivalent: as on Windows, the ring keeps its memory until the sequence ends | 2 days |
| Ring hand-over and IPC | `ring/src/ipc.rs` (Unix socket, `SCM_RIGHTS`) | **Use**: works as on Linux (tests pass). No named-pipe port as Windows needed | 0 |
| Running the stacker | Not started (`stack_api.rs:66-110` call `systemctl`) | **Reuse** the shape of `platform/stacker.rs` (Windows): the server starts `skyctl-stack watch` as a child and restarts it after 10 s. macOS has no Job Object: the stacker reads a pipe from the server and exits when it closes (so it dies with the server); `setpriority(PRIO_DARWIN_PROCESS, 0, PRIO_DARWIN_BG)` puts it in the background band (efficiency cores, throttled disk I/O: the nearest thing to `Nice=19` plus the idle I/O class); there is **no hard memory limit** like `MemoryMax`, so the server reads the stacker's footprint (`proc_pid_rusage`, `ri_phys_footprint`) and stops it over the limit, a soft equivalent that the guide states | 3 days |
| Priorities (`threadprio.rs`) | "set on Linux only" | **Build**: `pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE)` for the engine and camera threads, `QOS_CLASS_BACKGROUND` for the low ones. Parity: the same raised/refused status fields and the test that reads them. Also check that **App Nap and timer coalescing** do not slow the server when the window is hidden; if they do, hold a "latency critical" process activity while a recording or guiding runs | 2 days |
| Memory and buffer size (`memory.rs`) | every field `null`, so the buffer is never sized from free memory and the "memory is running low" notice never appears (the Windows trial showed how much that notice matters on a small machine) | **Build** a reader: total from `sysctl hw.memsize`, available from `host_statistics64` (free + inactive + purgeable + speculative, to be compared with Activity Monitor), own and stacker footprint from `proc_pid_rusage`. macOS compresses and swaps memory instead of refusing it, so a ring larger than real free memory would be compressed or swapped mid-burst: the sizing must stay conservative and be measured on an 8 GB Mac. Parity: `buffer_ceiling_mb` is pure and already tested on both systems | 2 days |
| Writing recordings | `capture/src/ser.rs` (direct I/O Linux only), `sink.rs:726` (`libc::sync()` after a burst), `sink.rs:735` (`sync_all` per file) | **Use** first. On macOS `fsync` does not flush the drive's own cache; Rust's `File::sync_all` uses `F_FULLFSYNC` there (to confirm against the toolchain's source), so ADR 0012's "saved means durable" holds through the per-file call, and `sync()` there does not wait. Later: `F_NOCACHE` as the counterpart of direct I/O, measured. Parity: the SER/FITS golden tests are byte for byte | 1 day |
| Stacker telemetry | `/proc`, `systemctl show`, `vcgencmd`, absent | **Use** (reports nothing) | 0 |

### 1.3 Files and drives

| Part | macOS today | Plan | Effort |
|---|---|---|---|
| Choosing a drive, free space, file system | `/Volumes` fallback: every entry is a "drive", file system `unknown`, no device, no UUID; `statvfs` and `access` work | **Build** `platform::macos::storage`: `getmntinfo` (mount point, `f_fstypename`: `apfs`, `hfs`, `msdos`, `exfat`; read-only flag), DiskArbitration for "removable / ejectable / USB" and the **volume UUID** (`kDADiskDescriptionVolumeUUIDKey`), so a drive is followed by its UUID as on Linux (ADR 0018). `/Volumes/Macintosh HD` (the system volume's link) and the data volume count as internal. FAT32 (`msdos`) maps to `vfat`, so the 4 GB rollover works unchanged. Parity: the shared case table of the Windows plan | 2-3 days |
| Eject | `udisksctl` / `umount` | **Build** (section 1.0); "who holds a file open" with `lsof +f --` on the mount point; the refusal while recording is the shared code's | 1 day |
| Files macOS adds to a drive | not handled | On FAT and exFAT drives macOS writes `._name` AppleDouble files, `.DS_Store`, `.fseventsd`, `.Spotlight-V100` and `.Trashes`. The file manager, the session list and the stacker's watch must ignore them, or a `._x.ser` shows up as a recording. Change M6 (it also affects a drive used on a Mac and then on a Pi) | 0.5 day |
| Paths | relative `data`, `skyctl.json`, `web/dist` | **Build** as Windows did: settings, password and logs in `~/Library/Application Support/app.skyctl.desktop` (the identifier the shell already uses); recordings in `~/Pictures/SkyCtl` until the person chooses (Pictures is not one of the folders macOS asks permission for; Desktop, Documents and Downloads are, and may be synced to iCloud); `web` and `sky` in `Contents/Resources`, libraries in `Contents/Frameworks` | 1 day |
| Logs, file manager, downloads | std file I/O, `tar` and `curl` | **Use** (macOS ships bsdtar and curl) | 0 |

### 1.4 The box: time, network, process

| Part | Plan | Effort |
|---|---|---|
| Time zone (`servertz.rs`) | **Use**: works today | 0 |
| Host name | Reading: **Use** (`hostname`, and `scutil --get LocalHostName` for the `.local` name). Renaming: **macOS** | 0.5 day |
| mDNS | **Use** the no-avahi path. The Mac itself answers `<name>.local` (Bonjour is part of macOS), so a phone can reach `http://<name>.local:8080` without an announce. An announce through `dns_sd` and the fleet's browse later | 0 |
| Wi-Fi, hotspot | **macOS**: the section shows its existing "not available" answer with a macOS reason key | 0.5 day |
| Passwords, access file | **Use**: Unix modes 0600 apply as on Linux, in the person's own folder | 0 |
| Start and stop | **A normal program** in stages 1-2 (a terminal; Ctrl+C runs the same flush as on Linux), then the menu-bar app. A `launchd` user agent only through the shell's "Start at login" (already `MacosLauncher::LaunchAgent`) | 1 day |
| Plate solver | **Off** (as on Windows) | 0 |
| Sky map data | **Use**: the base data in `Contents/Resources/sky`, replaced by each update; the colour picture downloaded from Settings > Sky into Application Support, kept across updates. A `.dmg` cannot ask a question while installing, so the Settings > Sky download is the only path (it already exists for Windows' silent installs) | 0.5 day |
| Texts that say `sudo`, `apt`, `systemctl`, or "Windows" | **Build**: macOS variants as new keys (ADR 0053), chosen by the server's platform; the Linux and Windows texts unchanged | 1 day |

### 1.5 macOS permissions and prompts

This section has no Windows counterpart worth the name; on macOS it decides much of what a first-time user sees.

| Prompt | When it appears for SkyCtl | What to do |
|---|---|---|
| **Gatekeeper** (first open) | A downloaded app that is not notarized: macOS refuses to open it. Since macOS 15 the old Control-click > Open override is gone; the person opens it once from System Settings > Privacy & Security > *Open Anyway*, then confirms. On Apple silicon every native program must carry at least an ad-hoc signature (Rust's linker already adds one; Tauri can ad-hoc sign the bundle with `signingIdentity: "-"`) | The guide shows the steps with pictures, or notarize (section 3) |
| **Application Firewall** | Only if the person has the firewall on (off by default): "accept incoming network connections?" for `skyctl-server`. For an app without a stable signature it is expected to ask again after every update (to check) | The guide says to allow it |
| **Local Network privacy** (macOS 15 and later) | **Not** for accepting connections: Apple's TN3179 lists "Listening for and accepting incoming TCP connections" as not requiring it, and macOS attributes a helper's access to the app that started it. Needed only for **outgoing** connections to the LAN (the fleet page, a future network mount or Alpaca) | `NSLocalNetworkUsageDescription` in the shell's `Info.plist`; nothing in version 1 connects out to the LAN |
| **Removable volumes** | The first time SkyCtl reads or writes a USB drive or a card, macOS asks whether it may access files on a removable volume | The guide says to allow it; the "drive not writable" notice names this setting as one cause |
| **Bluetooth** | When CoreBluetooth is used (a later Bluetooth mount; possibly when ZWO's EAF library is loaded) | `NSBluetoothAlwaysUsageDescription` from stage 1 |
| USB devices and serial ports | **No prompt** (outside the App Store sandbox, which SkyCtl does not use) | n/a |

A permission is stored against the app's code signature. With an ad-hoc signature that changes at every build, **macOS may ask again after each update** (likely, to be checked in stage 3). With a Developer ID signature it remembers. That is the strongest practical argument for signing on macOS (decision 3).

### 1.6 Tests and CI

| Part | Plan |
|---|---|
| Unit tests | `cargo test --workspace` on a macOS runner (`macos-latest` is Apple silicon), at most nightly. The conformance suites of the Windows plan (ring, storage reader, priorities, memory reader) get a macOS implementation and run there. A few tests may need `cfg` for macOS (the server's full suite was not run here) |
| Smoke and browser tests | `scripts/smoke.sh` runs on macOS as it is once the storage fallback is replaced (it ran here with a pre-made folder). The planetary Playwright subset of the Windows plan, against the macOS server, nightly. WebKit matters here: the app's window is WKWebView, and the 2026-12-19 measurement showed WebKit about 20 times slower over plain HTTP to a `.local` name than on `127.0.0.1`; the window loads `http://localhost:8080` (as the Windows shell does) and Playwright's WebKit project checks the map there |
| What no runner checks | Cameras, mounts, drives, the permission prompts, Gatekeeper on a downloaded file, the updater replacing a real install |

## 2. Changes to shared and Linux code (each needs the owner's explicit approval)

All are meant to leave Linux exactly as it is; the Linux tests do not change. The Windows changes L1 to L9 are already in.

| # | Change | Files | Why |
|---|---|---|---|
| M1 | The macOS development fallbacks become real `cfg(target_os = "macos")` branches calling `platform::macos`, and anything that is neither Linux, Windows nor macOS keeps a stub that answers "not available" (ADR 0094 rule 3: never a fallback that looks as if it worked) | `storage.rs`, `threadprio.rs`, `memory.rs`, `power.rs`, `stack_api.rs`, `ring/src/map.rs`, `api.rs` (ports), `wifi/netinfo.rs` | Today a Mac silently takes stubs written for development |
| M2 | `platform::macos` beside the Windows module (`crates/server/src/platform/` becomes `platform/windows/` and `platform/macos/`, a pure move with `scripts/check-move.sh`, or the macOS files go beside them with a prefix: the owner's choice of layout) | `crates/server/src/platform/**` | One place per system, as now |
| M3 | `vendorlib` looks in `../Frameworks` beside the binary on macOS (in the bundled slot; the order override, bundled, system is unchanged) | `core/src/vendorlib.rs` | App bundles keep libraries there |
| M4 | The Player One camera uses `playerone_dll.rs` on macOS as on Windows; `playerone-sdk-sys` stays for Linux | `camera/Cargo.toml`, `camera/src/lib.rs`, `server/build.rs` (the macOS rpath branch goes) | The crate's macOS link is broken and old (section 0) |
| M5 | The page's `onWindows` (about 30 places in 21 files) becomes "the system manages this" for both desktop systems, and each reason that names Windows gets a macOS key (`status.platform` is already `macos`); the server's `opts.windows` gains a macOS counterpart for `/api/hello` | `web/src/platform.ts` and its callers, `web/src/i18n/*.json`, `crates/server/data/messages.en.json`, `boxinfo.rs` | Without it a Mac shows the Linux box's controls (section 0) |
| M6 | The file lists, the session index and the stacker's watch ignore `._*`, `.DS_Store`, `.fseventsd`, `.Spotlight-V100` and `.Trashes`. **This changes Linux behaviour** for a drive that was used on a Mac (those files stop being listed on the Pi) | `files.rs`, `browse.rs`, `stack/src/watch.rs` | Otherwise AppleDouble files appear as recordings |
| M7 | macOS-only dependencies under `[target.'cfg(target_os = "macos")'.dependencies]` (`libc` already has most calls; possibly `core-foundation` or `objc2` crates for DiskArbitration and IOKit); `scripts/licences.json` entries | `crates/*/Cargo.toml`, `Cargo.lock` | The Linux build does not compile them, but the lock file and the licence check change |
| M8 | A macOS workflow apart from `ci.yml` (the pattern of `windows.yml`), never part of `CI passed` | `.github/workflows/macos.yml`, `scripts/ci-scope.sh` | Section 3 |
| M9 | The Tauri shell builds for macOS too: either it stays in `windows/shell/` with a macOS `bundle` section (its folder name then misleads), or it moves to `desktop/shell/` (a move that touches the Windows workflow and release job). Either way it stays outside the Cargo workspace. An addendum to ADR 0017 (no updater) and to ADR 0094 (or a new ADR: "macOS is experimental and never costs Linux anything") | `windows/shell/**` or `desktop/shell/**`, `release.yml`, `docs/adr/` | One shell for both desktop systems |

**Not proposed:** a `launchd` daemon installed system-wide (it would need an administrator and gives nothing a person at the Mac needs); a Homebrew formula or cask in version 1 (below); any change to the `.deb`, the systemd units or the udev rules.

## 3. Build, CI, packaging and signing

### Build

- **Locally on the owner's Mac, natively.** `aarch64-apple-darwin` is the Mac's own target: no zig and no cross-compiler. Proven here for the server and the stacker.
- **Intel Macs** (`x86_64-apple-darwin`) build on the same Mac with `rustup target add` and the Command Line Tools' SDK, which carries both architectures, and run there under Rosetta 2 (both shown in section 0). Apple says macOS 26 is the last release for Intel Macs and Rosetta stays general-purpose through macOS 27, then shrinks in macOS 28. GitHub's last Intel runner (`macos-15-intel`) is retired around August to autumn 2027. **Recommendation: Apple silicon only.** Intel is cheap to add as a universal binary (`lipo`) while Rosetta and the runner last, but some vendor libraries (ZWO's EAF) are thin per architecture, and nobody would test it.
- **Not from Linux.** Building for macOS needs Apple's SDK, which Apple licenses for use on Apple-branded computers, and the `.dmg` is made by Tauri "on a Mac". So CI builds on macOS runners, and local builds happen on the Mac. Nothing here needs a licence the owner has not already accepted by installing Xcode's Command Line Tools.

### CI (the Windows model)

- **A pull request that touches Rust:** none at first. The Linux runners cannot type-check macOS (no SDK); the owner's local builds catch most breaks. If breaks pile up, a `cargo check` on `macos-latest` for Rust pull requests, non-blocking.
- **macOS runner, nightly, on a `macos` label, on a change to the macOS files, and at tags:** build, the crates' tests and conformance suites, `smoke.sh`, the planetary browser subset. Public repositories do not pay for standard GitHub-hosted runners, macOS included; the limit is concurrency (GitHub documents at most 5 concurrent macOS jobs on the Free plan; check the organisation's plan). Estimate (unmeasured): 30-45 minutes a night.
- **At tags:** the `.app`, the `.dmg` and the updater's `.app.tar.gz` built on `macos-latest`, signed or not (decision 3).

### Packaging: the Tauri shell, a `.dmg` and the updater

- **The shell is the Windows one.** It compiles on the Mac today (section 0). For macOS it needs: the `macOS` bundle section (`Info.plist` keys of section 1.5, minimum macOS version, the `Frameworks` files), a menu-bar icon (a template image) instead of the tray icon, the sidecar names with `aarch64-apple-darwin`, and the stop path (`kill -INT` already exists) replaced by the server's own stop route so that a recording is never cut. The idle-only update rule and its tests (`windows/shell/logic`) are reused as they are.
- **Distribution:** a `.dmg` with the app and a link to Applications (Tauri `dmg` target). No installer questions are possible, so no colour-sky question: Settings > Sky has the download.
- **Updater:** Tauri's updater on macOS downloads a `.app.tar.gz`, checks it with the project's update key (the same key and `latest.json` as Windows, a new platform entry `darwin-aarch64`), and replaces the app. A file the app downloads itself is not marked as quarantined, so an update is expected to open without a new Gatekeeper step even unsigned (to check). The app must be in a folder the person can write to: an app dragged into `/Applications` by an administrator account is; a standard account's is not, so the guide suggests `~/Applications` there.
- **Homebrew:** not in version 1. Homebrew deprecated unsigned casks in 5.0 and announced that casks failing Gatekeeper are disabled from September 2026, so a cask would need notarization anyway.

### Code signing and notarization

| Option | What the person sees | Cost and work |
|---|---|---|
| **(a) Ad-hoc signed, not notarized** (the Windows choice, ADR 0094 rule 7) | First open: refused, then System Settings > Privacy & Security > *Open Anyway*, then confirm. The permission prompts of 1.5 may come back after every update | Free. The guide documents it |
| **(b) Developer ID + notarization** | Opens like any app; permissions are remembered across updates | Apple Developer Program, **USD 99 a year**; only the Account Holder can create the *Developer ID Application* certificate. An individual membership puts **the owner's legal name** in the signature that every user can see; an organisation membership needs a legal entity and a D-U-N-S number. The fee waiver is for non-profit, education and government legal entities only. Notarization needs the hardened runtime and **every** Mach-O in the bundle signed by us: the vendor libraries are re-signed with the project's identity (it rewrites their signature block: allowed for ZWO's MIT and Player One's licence; for ToupTek, QHY and SVBONY it adds to the risk already accepted for redistribution). The entitlement `com.apple.security.cs.disable-library-validation` keeps the `SKYCTL_*_LIB` overrides working. CI signs and notarizes with secrets: the `.p12` certificate and an App Store Connect API key (Tauri reads `APPLE_CERTIFICATE`, `APPLE_API_KEY` and related variables) |

Tauri's own docs warn that an unsigned app downloaded through a browser can be reported as "damaged and can't be opened"; ad-hoc signing avoids that wording but not the *Open Anyway* step.

## 4. Staged plan (planetary first)

### Stage 0: it builds and says what it lacks (2-3 days, no hardware)

M1 (stubs that answer "not available" everywhere, replacing the development fallbacks), M4 (Player One at run time), M5 (the page greys the system's controls on macOS), M7, M8 (the nightly workflow), the storage fallback fixed enough for `smoke.sh` to pass unchanged. **At its end:** the server and the stacker build on the Mac and on a macOS runner, start, pass the smoke test, and the page no longer offers Linux controls on a Mac. Nothing records reliably yet.

### Stage 1: the planetary interface on the simulators (about 1-1.5 weeks, no hardware)

The `shm_open` ring; the stacker supervisor; priorities; the memory reader and buffer sizing; the storage reader with UUIDs, FAT32 and eject; paths; keep-awake; the serial port list; the macOS message keys; the conformance suites on macOS; the planetary browser subset on WebKit. **At its end:** on an Apple silicon Mac, the simulated camera and mount give live view, tracking and guiding, SER bursts, stacking from memory and from disk, files and downloads, on the page in a browser on the Mac and from a phone on the LAN.

### Stage 2: planetary on real hardware (about 1 week of code, plus sessions on a Mac)

The bundled vendor libraries and the project-built `libusb`; ZWO and Player One cameras and wheels; a USB serial mount with re-find by serial number. **Hardware checks** (a macOS heading in `docs/project/hardware-checklist.md`):

- sustained frame rate of a ZWO and a Player One camera at full frame and at a planetary region, against the same camera on a Pi;
- a burst of several GB to the internal SSD and to a USB 3 drive (exFAT and APFS): throughput, no dropped frames, durable at the end; the removable-volume prompt;
- a guiding session on a USB serial mount: pulse timing, the AM3 3-second rule, the stuck-pulse check;
- pulling the mount's USB cable mid-command (ADR 0052 deadline);
- camera unplug and re-plug;
- the window hidden or minimised during a recording (App Nap), the lid closed on power with and without an external display, and the Mac on battery in Low Power Mode;
- an 8 GB Mac: the buffer sizing and the low-memory notice.

### Stage 3: the macOS app (about 1 week)

The shell's macOS bundle (menu-bar icon, `Info.plist`, `Frameworks`, sidecars), the `.dmg`, the updater entry, start at login (optional, off by default), M9, the ADR addenda, `docs/guide/macos.md` beside `windows.md`, and signing as decided. **At its end:** install from the `.dmg`, then updates are offered in the app and installed only when the person agrees and nothing runs.

### Stage 4: optional, only if someone takes it on

Bluetooth mounts over CoreBluetooth; QHY and SVBONY checked with devices; the battery stop and power off; Intel Macs; the mDNS announce and the fleet browse; remote access; a plate solver (ASTAP has a macOS build) and deep sky.

**Total to a usable planetary macOS build:** about 3 weeks of agent-assisted calendar time for stages 0-2 plus the sessions, then about 1 week for the app. Less than Windows' 4-5 weeks because the ring hand-over, serial I/O, the time zone and the shell already work, and there is no maker driver to install; the permission prompts and the signing decision take some of that back.

## 5. Risks

- **The Mac is not a Pi.** A MacBook sleeps when its lid closes, throttles when hot, and runs other apps; App Nap and timer coalescing may slow a hidden app. None of that is measured.
- **The vendor libraries' minimum versions differ** (EAF arm64 macOS 27, ASI and QHY arm64 macOS 15, others 11 to 14): a person on an older macOS gets some devices and not others. The status bar and the device list must name the reason, and the supported minimum is the highest one we ship (likely macOS 15, or 27 if the EAF must work).
- **Memory pressure behaves differently:** macOS compresses and swaps instead of refusing, so a too-large ring degrades a burst instead of failing at the start.
- **`libusb` becomes ours to build and ship** on macOS, with an LGPL notice.
- **Unsigned on macOS is harsher than on Windows:** the *Open Anyway* path is hidden in System Settings, and permissions may be asked again after every update.
- **The Player One crate and INDI's copies are not the makers' own downloads**: each file is pinned by sha256 as on Windows, and the Player One and ZWO files come from the makers.
- Nobody on the project runs a Mac at a telescope; the owner's development Mac has no cameras attached for this work.

## 6. Decisions for the owner

1. **Go or no go**, and whether ADR 0094 is amended to cover macOS or a new ADR is written. *Recommendation: amend ADR 0094 ("Windows and macOS are experimental"): the rules are the same.*
2. **Approve M1 to M9 as a block, or one by one.** M6 is the only one that changes something on Linux (macOS's hidden files stop being listed). *Recommendation: yes, M6 included.*
3. **Signing:** ad-hoc only (free, the Windows choice) or Developer ID with notarization (USD 99 a year, the owner's legal name or an organisation in the signature). *Recommendation: ad-hoc for stages 0-2 testers; decide before stage 3, leaning to Developer ID, because the permission prompts may otherwise return after every update.*
4. **Apple silicon only, or also Intel?** *Recommendation: Apple silicon only; Intel Macs end with macOS 26.*
5. **Vendor libraries in the macOS app:** the same set as Windows (ZWO, Player One, ToupTek, QHY, SVBONY), with QHY and SVBONY from INDI's copies and no licence from either maker, or only ZWO and Player One (licences that grant it) plus ToupTek after asking. *Recommendation: ZWO and Player One from the makers; ask ToupTek; QHY and SVBONY only if the owner accepts the same risk as on Linux and Windows.* Also: ship a project-built `libusb` (needed by four of them).
6. **Where the shell lives:** keep `windows/shell/` and add macOS, or move it to `desktop/shell/` once. *Recommendation: move it once, in its own pull request, before stage 3.*
7. **Lowest macOS version supported.** *Recommendation: macOS 15 (what the ZWO and QHY camera libraries require), with the EAF greyed below macOS 27.*

**What the owner does himself:** run stages 1-2 on his own Mac (the agents do not operate his devices); if decision 3 is Developer ID, enrol in the Apple Developer Program as Account Holder, create the certificate and the App Store Connect API key, and put them in the repository's secrets; send the ToupTek question; and, as for Windows, name a Mac and devices (or a volunteer) for the stage 2 checks.

**What can be verified without hardware:** everything of stages 0, 1 and most of 3: builds, unit and conformance tests, the smoke test, the browser subset in WebKit, the stacker supervisor, the ring under load, the storage reader with a disk image (`hdiutil` can make and attach FAT32 and exFAT images, so the drive-following and eject paths can be tested on a runner without a USB drive), keep-awake (`pmset -g assertions` shows the assertion), the `.dmg`, the updater against a test release, and Gatekeeper's behaviour on a quarantined download.

## Sources

- ZWO SDK downloads (Linux and macOS archives): <https://www.zwoastro.com/software/>; Product SDK page (Windows builds listed): <https://www.zwoastro.com/software/product-sdk/>
- Player One software (macOS camera SDK 3.11.0 and filter wheel SDK 1.2.3): <https://player-one-astronomy.com/service/software/>
- QHYCCD downloads (no macOS SDK listed, 2026-12-25): <https://www.qhyccd.com/download/>
- INDI third-party libraries (macOS builds of ZWO, Player One, ToupTek, QHY, SVBONY), commit `683fe3e71ec652ee9d6d84677b3ccc1de9a4378f`: <https://github.com/indilib/indi-3rdparty>
- Apple TN3179, Understanding local network privacy: <https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy>
- Apple, updates to runtime protection in macOS Sequoia (Control-click override removed): <https://developer.apple.com/news/?id=saqachfa>
- Apple Developer Program membership and fee waivers: <https://developer.apple.com/support/compare-memberships>, <https://developer.apple.com/support/membership-fee-waiver/>
- Intel Macs and Rosetta 2: <https://www.macrumors.com/2025/06/10/apple-to-phase-out-rosetta-2/>
- GitHub, macOS 13 runner retired and the end of x86-64 macOS runners: <https://github.blog/changelog/2025-09-19-github-actions-macos-13-runner-image-is-closing-down/>
- Homebrew 5.0.0 and 6.0.0 (casks failing Gatekeeper disabled from September 2026): <https://brew.sh/2025/11/12/homebrew-5.0.0>, <https://brew.sh/2026/06/11/homebrew-6.0.0/>
- Tauri 2: macOS signing <https://v2.tauri.app/distribute/sign/macos/>, DMG <https://v2.tauri.app/distribute/dmg/>, updater <https://v2.tauri.app/plugin/updater/>
