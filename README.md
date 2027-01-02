<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/mark.svg">
    <img src="assets/brand/mark-light.svg" alt="SkyCtl" width="128">
  </picture>
</p>

<h1 align="center">SkyCtl</h1>

<p align="center">
  <a href="https://github.com/skyctl-space/skyctl/actions/workflows/ci.yml"><img src="https://github.com/skyctl-space/skyctl/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/skyctl-space/skyctl/releases/latest"><img src="https://img.shields.io/github/v/release/skyctl-space/skyctl" alt="Latest release"></a>
  <a href="https://skyctl.app/skyctl/manual/"><img src="https://img.shields.io/badge/docs-user%20manual-blue" alt="User manual"></a>
  <a href="https://github.com/sponsors/skyctl-space"><img src="https://img.shields.io/badge/sponsor-%E2%9D%A4-ea4aaa?logo=githubsponsors&logoColor=white" alt="Sponsor"></a>
</p>

<p align="center">
  <img src="docs/img/real/disc-and-prominence.jpg" alt="An H-alpha solar disc and the prominence lane of the same cycle, with the disc masked" width="900"><br>
  <sub>One cycle of a prominence recording, straight from a SkyCtl session in H-alpha (colour added for display): the disc lane (left) and the long-exposure lane with the coronagraph mask (right).</sub>
</p>

**SkyCtl is a small observatory computer for the Sun, the Moon and the planets (and, as a Beta, the deep sky).** It lives next to the telescope, on a Raspberry Pi or an x86 mini PC or laptop (there are apps for Windows and Apple silicon Macs too), and you run it from the browser on your phone: find the target, centre it, hold it there, record, and look at the result, without a keyboard or a laptop at the scope. It began as a solar tool and the Sun is still the best-supported target.

> **SkyCtl was called RustFlare up to version 0.24.** It is the same program under a new name, and the new name is why the repository, the package and the commands changed (`skyctl`, `skyctl-diag`, ...). Settings, calibration and recordings are kept. Since 0.27 the old package name, commands and `RUSTFLARE_*` settings are no longer accepted: a computer still on 0.24 or older installs SkyCtl 0.26 first, see [Moving from RustFlare](docs/guide/updating.md#coming-from-rustflare-024-or-older). It is not the earlier Tauri prototype of the same name that the `skyctl-space` organization once had (a different code base under another licence). <!-- rustflare-legacy -->

**Contents:** [Screenshots](#screenshots) · [Who it is for](#who-it-is-for) · [Why it exists](#why-it-exists) · [A session, step by step](#a-session-step-by-step) · [What you get](#what-you-get) · [How it differs](#how-it-differs-from-other-projects) · [What you need](#what-you-need) · [Install](#install) · [Status](#status) · [Try it without hardware](#try-it-without-hardware) · [Documentation](#documentation) · [Support](#support-the-project)

## Screenshots

Real pictures from real sessions, none of them simulated: the app on a tablet and a frame taken with it. They are captures from different dates and versions, and the screen may have changed since: each caption says when it was taken. More will be added as they are captured. To add one, put the file in `docs/img/readme/` (under about 400 KB) and add a figure under the right heading.

### Live view and tracking

<p align="center">
  <img src="docs/img/readme/tracking-saturn.jpg" alt="The SkyCtl Track tab on a tablet: tracking Saturn, calibrated, guiding locked at 3.1 pixels, with the live view, the tracking circle and the left rail" width="900"><br>
  <sub>Following Saturn: the Track tab holds the planet within about 3 px while it is guided (SkyCtl v0.17.0, 2026-12-07; ZWO ASI533MC Pro).</sub>
</p>

### Recording the Sun

<p align="center">
  <img src="docs/img/readme/recording-sun-ha.jpg" alt="The SkyCtl Record tab on a tablet while recording the Sun in H-alpha: a partial disc with its limb followed by the tracking circle, the guiding state, the recording progress, the RAM buffer and the Pause and Stop buttons" width="900"><br>
  <sub>Recording bursts of an H-alpha Sun that is larger than the frame, while the limb is followed and the mount is guided (SkyCtl v0.19.0, local build, 2026-12-08; Player One Apollo-M MINI, Lunt with a 3x Barlow). The Record tab has been redesigned since: expect it to look different.</sub>
</p>

<p align="center">
  <img src="docs/img/readme/prominences-sun-ha.jpg" alt="The SkyCtl Track tab on a tablet with the Prominence view on: the solar disc is blacked out so the prominences on the limb show, the tracking circle follows the limb, and the recording bar under the picture shows the burst progress with a Pause button" width="900"><br>
  <sub>Prominences on the limb with the disc blacked out (the software coronagraph) while the limb is tracked and bursts are recorded; the bar under the picture follows the recording (SkyCtl v0.19.0, local build, 2026-12-08; same equipment). The guiding card shows it still settling (about 30 px) when the picture was taken.</sub>
</p>

### Pictures

<p align="center">
  <img src="docs/img/readme/saturn.jpg" alt="Saturn with its rings seen almost edge-on, a single colour frame on a black sky" width="360"><br>
  <sub>Saturn, a single colour frame (cropped, no stacking) taken with SkyCtl, 2026-12-06: ZWO ASI533MC Pro on a C11 with a 2x Barlow.</sub>
</p>

<p align="center">
  <img src="docs/img/readme/sun-ha-processed.jpg" alt="The Sun in H-alpha: a partial disc with prominences on the limb and filaments, plages and an active region on the disc, in orange" width="900"><br>
  <sub>The Sun in H-alpha, 2026-12-08: a stack from a SkyCtl recording (Player One Apollo-M MINI on a Lunt solar telescope with a 3x Barlow, tracked and guided by SkyCtl), processed with ImPPG and PixInsight by the owner.</sub>
</p>

## Who it is for

- You image the **Sun** (H-alpha or white light), the **Moon** or the **planets** with a small astronomy camera and a motorised mount, and you would rather stand next to the telescope with a phone than sit at a laptop.
- You want **raw recordings** you can process in the stacker of your choice, and a way to **keep the target centred** while you record.
- You are comfortable installing a package on a small Linux computer, or following the guide to do so. No programming is needed to use it.

Deep-sky imaging is there too, as a **Beta**: targets, framing, a night plan, a star guider, plate solving and a live stack, all tested on the simulators only and not yet through a full real night ([the guide](docs/guide/deep-sky.md)). Solar and planetary stays the default and the best-supported use: see [how it differs](#how-it-differs-from-other-projects).

## Why it exists

Most astronomy control software is built for deep-sky imaging: long exposures, plate solving, guide stars. The Sun has none of that. It is enormous and bright, there are no stars to solve against or guide on in the daytime, the seeing changes the picture every few milliseconds, and what you want is thousands of short frames, kept raw, to be stacked afterwards. A tracker has to follow the *disc* it sees, not a star, and clouds, shadows and a hand over the lens must not send the mount somewhere else.

SkyCtl is built around that:

- **The disc is the guide star.** It finds the Sun's limb in the live picture (the full disc, a partial disc, or a sunspot), keeps one model of where the Sun is, and corrects slow drift only. It never acts on a single measurement: a cloud that makes the detector jump by hundreds of pixels moves nothing.
- **Raw data is the product.** Recordings are raw SER or FITS, straight from the camera, through a RAM buffer so a slow drive never limits a fast camera. Everything else (debayer, stretch, masks) is for display only, and says so. The files open in Siril, AutoStakkert, PIPP and any other SER tool.
- **Prominences and the disc together.** A software coronagraph blacks out the disc so you can set the exposure for prominences, and *+ Prominence* records a disc lane and a long-exposure lane in one cycle.
- **A stacker that stays out of the way.** A separate low-priority program stacks bursts with multi-point alignment while you keep recording, and gives the machine back to the recorder when it needs it.
- **A screen that does not move.** The page never scrolls and the picture keeps its size: anything that comes and goes is a chip on the picture, so a thumb never lands on a different button than it aimed at. A profile (Sun in H-alpha or white light, Moon, Planet) adapts the words and the defaults; what does not apply is greyed with its reason, never hidden.
- **Honest about what is proven.** Every driver has simulators and mock-port tests, and CI runs the whole thing, browser included, without hardware. What has been run on a real device and what has not is listed in the [hardware checklist](docs/project/hardware-checklist.md), and anything unverified says so in the app and the docs.

## A session, step by step

This is what a first session looks like. Each step is a tab or a strip on the one screen; a guided tour walks a first-time user through them.

1. **Set up (once).** Pick a *profile* (what you are imaging), describe your *optical setup* (telescope, Barlow or reducer, camera) and your *site*. [Getting started](docs/guide/getting-started.md), [Profiles](docs/guide/profiles.md)
2. **Connect.** Open the camera and the mount (*Find my mount* asks each serial port which one answers), and let the Pi send the time and place to the mount if it needs it. [Aim](docs/guide/aim.md)
3. **Aim.** *Go to Sun* (or the Moon, or a planet from Mercury to Neptune) slews from your site and the computer's clock and switches on tracking at the right rate. Centre with the slew pad and the centring aids. [Aim](docs/guide/aim.md)
4. **Hold.** Calibrate once, then turn on guiding: it follows the disc and corrects slow drift only. [Track](docs/guide/track.md)
5. **Focus and expose.** Focus assist gives a sharpness score and history, with an electronic focuser and autofocus where you have one; the histogram, the stretch and the prominence view help you set the exposure. [Camera](docs/guide/camera.md)
6. **Record.** Single frames, a sequence or scheduled bursts ("100 frames every 30 s") as SER, PNG or FITS, with darks and flats if you take them. *After each burst* you choose to keep the video, stack it, or both. [Record](docs/guide/record.md), [Recording modes](docs/guide/recording-modes.md), [Stacking](docs/guide/stacking.md)
7. **Look and download.** The **Files** room shows stacks as thumbnails, checks recordings (frame count, measured fps, *mostly dark*, *incomplete*), and downloads a file or a whole folder from the phone.
8. **Put it away.** Send the mount home, eject the drive safely, and optionally power the computer off when the last recording ends. If something goes wrong: [Troubleshooting](docs/guide/troubleshooting.md).

## What you get

| When you are... | SkyCtl gives you |
|---|---|
| **Aiming** | Go to the Sun, the Moon and the planets from Mercury to Neptune; plate solving for where the telescope really points; a slew pad with speeds from the mount; home and search home; the state the mount itself reports; mount time and place check and sync |
| **Holding the target** | Disc, partial disc and surface-feature tracking; automatic calibration of both axes; a gentle drift-only guider with an error graph; recovery after a camera or mount drops |
| **Setting up the camera** | Exposure, gain, offset, 8 or 16 bit, a frame-size (ROI) choice for higher frame rates, a histogram per colour, temperature, the cooler, fan and anti-dew heater of cooled ZWO cameras, darks and flats |
| **Focusing** | Focus assist for the Sun and for planets, an electronic focuser (ZWO EAF; Gemini), autofocus, and a saved in-focus position per optical setup |
| **Recording** | SER, PNG and FITS; single frames, sequences, scheduled bursts, HDR lanes and prominence lanes; a RAM buffer; FAT32-safe file splitting; a safe-eject button; folders and a `catalog.json` that explain themselves |
| **Stacking** | A multi-point, low-priority stacker; keep best frames, with flats and darks; stacks as thumbnails and re-stack from the Files room |
| **Running it** | Signed apt updates; the Settings modal (the gear); a field Wi-Fi hotspot; password; a battery and power monitor that stops and saves a recording before a laptop runs flat, and warns a Pi of a weak supply; keep-awake while recording |
| **Working with others** | A documented HTTP API with an OpenAPI description, an event journal and a small MCP server, so scripts and assistants can read state and, with permission, act; the interface in English, Spanish and French |

The complete list is in [What it does](docs/guide/features.md).

## How it differs from other projects

| | |
|---|---|
| **Deep-sky suites** (KStars/Ekos with INDI, N.I.N.A., ASIAIR and similar) | Excellent for long-exposure imaging, plate solving and star guiding. SkyCtl began on the other side and is not yet their equal: it has plate solving (astrometry.net), a star guider and a deep-sky workflow (targets, framing, a night plan, a live stack) as a **Beta** tested on the simulators only, and its home is the solar, lunar and planetary side. |
| **Desktop capture programs** (FireCapture, SharpCap) | Mature, rich capture tools on a PC at the telescope. SkyCtl runs headless on a small computer, adds mount control and disc tracking, and is controlled from a phone. It does not replace their processing features. |
| **Stackers and processors** (AutoStakkert, Siril, PIPP) | SkyCtl records files these tools open, and includes its own stacker for a quick result at the telescope. For your best final image, use whichever stacker you prefer on the raw recordings. |
| **Vidoxide** | SkyCtl borrows ideas and code from it ([NOTICE.md](NOTICE.md)); SkyCtl is a headless server with a web interface, mount control, disc tracking and a stacker. |

It is open source (MIT), written in Rust (server) and React (interface), has a documented HTTP API with an OpenAPI description, and a small [MCP server](docs/reference/agents.md).

## What you need

- **A computer for the telescope:** a **Raspberry Pi 5** (a Pi 4 works; 8 GB is best if you stack) with the official power supply and cooling, **or** an **x86-64 Linux computer** (a mini PC, an old laptop, a virtual machine) with Debian 12 or Ubuntu 22.04 or newer.
- **Or Windows 10 or 11 (64-bit):** on real hardware only two cameras and one mount on one PC have been tried, and there is no promise of parity or testing ([SkyCtl on Windows](docs/guide/windows.md)).
- **Or an Apple silicon Mac with macOS 15 or newer:** a menu bar app; some things of the Linux computer are left to macOS ([SkyCtl on macOS](docs/guide/macos.md)).
- **A camera:** Player One, ZWO ASI or ToupTek (USB 3 for full speed); SVBONY cameras are **experimental**, never run on a real one; QHY cameras are supported but **untested** (not yet run on a real QHY camera: a tester is wanted, see [Hardware](docs/reference/hardware.md#qhy-cameras)). The built-in simulators let you try everything without one.
- **A mount** (optional, for tracking): ZWO AM3 family (USB or Bluetooth), iOptron CEM70 and HAE69C, OnStep controllers, Sky-Watcher, or Celestron (**experimental**, through the hand control: Go to and tracking, no guiding, not yet tried on a real mount).
- **A focuser** (optional): ZWO EAF, or Gemini.
- **A drive for the recordings:** a USB stick or SSD (not the Pi's SD card).
- **A phone, tablet or computer** on the same network, or the Pi's own field hotspot.

More in [Hardware](docs/reference/hardware.md).

## Install

A package for the **Raspberry Pi** (arm64) and for an **x86-64 Linux computer** (amd64: a mini PC, a laptop or a virtual machine), installable from a signed apt repository, so that updates are `sudo apt update && sudo apt install skyctl`.

- **From a blank card to the screen on your phone:** the [Installation guide](docs/guide/install.md), with a path for a Raspberry Pi and one for a mini PC, laptop or virtual machine.
- **Connect from a phone** (the Home Screen app, a password): [Phone setup](docs/guide/phone-setup.md).
- **macOS:** a disk image for Apple silicon Macs (macOS 15 or newer) on the [releases page](https://github.com/skyctl-space/skyctl/releases), from 0.37.0. It is signed with an Apple Developer ID and notarised by Apple: read [how to install it and what is supported](docs/guide/macos.md) first.
- **Windows:** an installer on the [releases page](https://github.com/skyctl-space/skyctl/releases), from 0.34.0. It is unsigned and has been tried with only two cameras and one mount on one PC: read [how to install it and what is supported](docs/guide/windows.md) first.
- **The user guide:** [docs/index.md](docs/index.md), published at <https://skyctl.app/skyctl/manual/>.

## Status

Developed against a Raspberry Pi 5, a Player One Apollo-M MINI, a ZWO ASI174MM Mini, a ZWO AM3 and an iOptron HAE69C.

| Area | State |
|---|---|
| ZWO AM3 over USB and Bluetooth: connect, tracking, nudge, send home, Go to Sun | **Verified on the real mount** |
| Capture path: camera and USB stick on separate USB 3 controllers (~57 fps at 1944x1472, 3.4 GB sequence) | **Verified on the Pi** |
| Storage, 4 GB FAT32 split, camera settings restore, package install and upgrade | **Verified on the Pi** |
| Flats, guider on a real sky, prominence tools, USB recovery, iPhone app | Built and tested on the simulators; **waiting for a real-hardware check** ([checklist](docs/project/hardware-checklist.md)). Tracking on real H-alpha images, safe eject, focus assist and the coronagraph lanes have been run on the Sun and are listed there |
| iOptron HAE69C over USB: connect (model code `0066`), slews, home, search home, tracking, the mount's site and time | **Verified on a real mount**: slews, Send home, Search home, tracking, site and time (replies take 300 to 600 ms). Guiding and Go to Sun after a time sync are still to be checked |
| ZWO ASI174MM Mini: open, controls, frames | **Verified on the Pi on a USB 2 port** (8.7 fps at 16-bit); the USB 3 frame rate is not measured |
| x86-64 Linux package (mini PC, laptop, virtual machine) | Built, installed in clean Debian 12, Ubuntu 22.04 and 24.04 containers and smoke-tested there; **nothing with a camera or mount has run on an x86 computer yet** |
| Windows app | Tried on one Windows 10 PC with two cameras (Player One Apollo-M MINI, ZWO ASI462MM) and one mount (ZWO AM3 over USB): install, update, live view, recording, stacking from disk, slew pad, Go to Sun, Stop, Send home. **No guiding, flip or other device tried** ([what is supported](docs/guide/windows.md), [trial](docs/project/2026-12-25-windows-first-hardware-trial.md)) |
| macOS app | For Apple silicon Macs with macOS 15 or newer; the ZWO EAF focuser needs macOS 27 ([what is supported](docs/guide/macos.md)) |
| Celestron mounts; SVBONY cameras | **Experimental**: tested against stand-ins only (one NexStar 6SE has been read, never moved) |
| ZWO ASI533MC Pro cooler (run on 2026-12-17: cooling, changes, switch-off) | **Verified on a real camera**, simulators otherwise; the fan and anti-dew switches are not confirmed |
| ZWO ASI fan and anti-dew; ASI colour cameras; the Moon and Planet profiles; optical setups on a real telescope | Built and tested on the simulators (and a fake SDK); **waiting for the real device** |

See [docs/project/roadmap.md](docs/project/roadmap.md) for the plan and milestones.

## Try it without hardware

```sh
cd web && npm install && npm run build && cd ..
cargo run --release -p skyctl-server        # http://localhost:8080
```

Open the *simulated camera*, connect the *simulator* mount, start tracking. `scripts/smoke.sh` does the same through the API. See [Development](docs/project/development.md) for tests and builds.

## Documentation

The [user guide](docs/index.md) (what each screen does, troubleshooting, field networking), the reference (API, hardware, agents) and the developer material: [architecture](docs/project/architecture.md) and the [decisions](docs/adr/README.md). The plan is in the [roadmap](docs/project/roadmap.md); the open issues are the backlog.

## Support the project

SkyCtl is built and tested in the open on one person's telescope. If it is useful to you, you can support the work on [GitHub Sponsors](https://github.com/sponsors/skyctl-space); issues, field reports from your own equipment (the hardware checklist says what is still untried) and pull requests help just as much.

## Security

By default there is **no password** and the server can slew a mount: use a trusted network, or set a password (on a plain http page it is not encrypted: use a network you trust, [Phone setup](docs/guide/phone-setup.md)). It is built for a telescope on a LAN, not for exposure to the internet.

## Credits

Based on ideas and code from [Vidoxide](https://github.com/GreatAttractor/vidoxide) (MIT), see [NOTICE.md](NOTICE.md).

The package includes SVBONY's camera SDK (no licence stated, see [NOTICE.md](NOTICE.md)). The package includes ToupTek's SDK (libtoupcam, version 60.33015.20261024, (c) ToupTek), used to drive ToupTek and compatible cameras. ZWO's and Player One's SDK libraries ship with it under their own licences ([NOTICE.md](NOTICE.md), [ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md)).

The package includes QHY's SDK (libqhyccd, version 26.07.28, (c) QHYCCD) and QHY's camera firmware, used to drive QHY cameras. QHY's SDK has no licence text; see [NOTICE.md](NOTICE.md) and [ADR 0055](docs/adr/0055-qhy-cameras-filter-wheels-and-focuser.md). It also includes SVBONY's camera SDK (libSVBCameraSDK 1.13.4, (c) SVBONY), which has no licence text either ([ADR 0043](docs/adr/0043-bundle-zwo-sdk-libraries.md), addendum).
