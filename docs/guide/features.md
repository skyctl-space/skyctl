# What it does

**Mount** (ZWO AM3 family over USB or Bluetooth; iOptron CEM70 series and the HAE69C over USB; OnStep controllers such as the ML Astro SAL over USB; a driver for Sky-Watcher motor controllers over USB; a simulator)
- **Go to Sun** (and the Moon, Mars, Jupiter and Saturn): slews to the target's current position from your site and the Pi's clock, then switches on tracking at the solar, lunar or sidereal rate. **Send home**, **Search home** (iOptron), a slew pad with remembered speed (the speeds come from the mount's driver; if the page loses its connection while a button is held, the move is stopped by itself within about a second, and a notice says so), and the state the mount itself reports (it follows changes made with the mount's own buttons).
- **Find my mount** asks each serial port which mount answers. **Mount time and place** reads the mount's own site and clock, compares them with the Pi's and can send the Pi's (by itself on connecting, if you leave that on): the HAE69C has no clock battery and restarts from 2017-01-01.
- USB re-enumeration and Bluetooth link loss are detected; the mount is found again automatically.

**Cameras** (Player One, and ZWO ASI through the vendor library, which is loaded at run time; a simulator)
- **Frame size (ROI)**: read out the centre 75/50/25 % of the sensor for a much higher frame rate (57 fps full frame, 153 fps at 50 % on the Apollo-M MINI over USB 3).
- Exposure, gain, offset and 8/16-bit with a logarithmic exposure slider, histogram with clipping warning (separate red, green and blue curves for a colour camera), sensor temperature, device datasheet card with a photo, and HCG and unity gain marks under the gain slider where the catalog knows them.
- **Cooler, fan and anti-dew heater** for ZWO ASI cooled cameras (for example the ASI533MC Pro). Switching off is immediate.
- Colour cameras: a colour live view with white balance; recordings stay raw (undemosaiced); the stacker makes colour stacks (three planes, not white balanced).
- A camera on a USB 2 link says so (a cooled 3008 x 3008 camera gives 4.5 fps on USB 2 and 19.9 on USB 3).
- **Darks** (cap on, same exposure and gain) and **flats**: guided workflow (cap on, check level, capture), automatic exposure to about 50 %, master flat applied to the live view (recordings stay raw) and remembered across restarts.

**What are you imaging?** A **profile** (Sun in H-alpha or white light, Moon, Planet, Other) adapts the words, the target the tracker looks for, the expected size, the meridian flip target and the FITS `OBJECT`; what does not apply is greyed with its reason, never hidden. **Optical setups** (one dropdown and a Manage dialog) remember a telescope with its Barlow or reducer, pixel size, profile, flat and dark.

**Tracking and guiding**
- Follows the **full disc**, a **partial disc** (fitted from the visible limb, with the expected radius from your optics and a measured fallback) or a **surface feature** such as a sunspot.
- Automatic calibration of both mount axes, then a guider that corrects **slow drift only**: it averages away the seeing, uses a dead band and gentle pulses. All parameters are adjustable.

**Live view**
- A fixed screen that never scrolls: the picture, a **Start** strip (Start and Snap, with one line saying what the recording keeps), six tabs, and a **rail** beside the picture (slew, plate solve, go to, focuser, zoom, prominence view, stretch, overlays, region, display, widgets) whose panels float over the picture. **Hide controls** leaves only the picture. A **Set up N of 5** strip walks through the first session.
- Draggable, semi-transparent **overlays**: camera/screen/disk fps, exposure, gain, temperature, mount state, flat applied, recording, RAM buffer, guiding error graph, histogram, and where the mount points with the time to the meridian.
- **Guided tours and a glossary**: the first run asks what you want to do (just record, follow with a mount, many recordings and stacking, everything) and lights up the controls that matter, in order of complexity; the **?** opens the guides again, and a small **i** after a word opens its meaning. The text lives in one place and the manual's walkthrough and glossary pages are generated from it.
- Centring aids (bullseye, Sun outline), zoom, brightness/contrast/gamma, auto-stretch, H-alpha tint.
- **Prominence view**: a software coronagraph that blacks out the disc so you can judge the exposure for prominences. **Prominence pair** capture saves a disc frame, a longer exposure and their composite; the **+ Prominence** recording saves both as raw lanes.
- **Focus tab**: focus assist for the Sun (surface detail) and for planets (limb, bands and ring edges): a sharpness score and its history, an electronic focuser (the ZWO EAF; a driver for the Gemini focuser) with **autofocus** and a saved in-focus position per optical setup.

**Recording**
- **Single frames, sequences and scheduled bursts** ("100 frames every 30 s"), **HDR lanes** and a **+ Prominence** lane recording, as **SER** videos, **PNG** or **FITS** files, through a **RAM buffer** so a slow disk never limits a fast camera; choose to wait for the disk or **drop frames** when the buffer is full. Pause and resume, and an optional "send the mount home when finished".
- **After each burst**: *Keep video*, *Video + stack*, *Stack only* or *Best frames + stack*, with a separate low-priority stacker program (the stacker restarts itself if it stops); a colour camera stacks as three planes.
- **Folders that explain themselves**: recordings go to `<date>/<target>_<camera>_<setup>/`, darks and flats to a library per camera with their settings in the name, and every recording folder has a `catalog.json` naming the dark and flat for each recording (read by the stacker, exportable with its calibration). A master dark or flat remembers the settings it was taken with and the app says what differs.
- **USB drive** selection with free-space and FAT32 safeguards (4 GB files continue in numbered parts), a **safe eject** button, and recording to the Pi's own SD card with a reserve kept free.
- A full-screen **file manager** (**Files** in the header): a folder tree, stacks as a thumbnail grid, check recordings (frame count, measured fps, brightness; flags *mostly dark* and *incomplete*), download a file or a whole folder as a `.tar`, delete in bulk, re-stack.

**Running it**
- Installs and upgrades as a Debian package (a `.deb` from the releases page, or the signed apt repository; releases are made by pushing a tag, a build from your own checkout is installed with `scripts/pi-deploy.sh`); settings (site, optical setups, flats, guiding, storage, UI layout) survive reboots; auto-reconnect of camera and mount.
- **User guide** with screenshots: [docs/guide/](docs/index.md), published at https://ddompe.github.io/rustflare/manual/. Start with [Getting started](docs/guide/getting-started.md); problems are covered in [Troubleshooting](docs/guide/troubleshooting.md).
- **Field Wi-Fi hotspot** (`rustflare-hotspot`) for use without a network, with an automatic way back to the previous Wi-Fi ([docs/guide/hotspot.md](docs/guide/hotspot.md)).
- Opt-in **session log** (what the tracker and guider saw, plus small frames) and a replay test harness for building regression fixtures from real sessions.
- Optional **password** (HTTP Basic; over plain http it is not encrypted, so use it on a network you trust).
- Built-in simulators for the camera and mount (including a Moon, a planet and a cooled colour camera), so everything can be tried without hardware; Playwright browser tests (phone and desktop) run in CI.

Based on ideas and code from [Vidoxide](https://github.com/GreatAttractor/vidoxide) (MIT), see [NOTICE.md](NOTICE.md).

The package includes ToupTek's SDK (libtoupcam, version 60.33015.20261024, (c) ToupTek), used to drive ToupTek and compatible cameras, and QHY's SDK (libqhyccd, version 26.07.28, (c) QHYCCD) with QHY's camera firmware, used to drive QHY cameras (supported, untested).

The state of each feature on real equipment is in the [hardware checklist](../project/hardware-checklist.md). How to use them is in the [tour of the screen](screen.md).
