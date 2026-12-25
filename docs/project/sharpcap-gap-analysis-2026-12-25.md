# SharpCap gap analysis (2026-12-25)

What SharpCap (the Windows capture program, free and Pro editions) offers that SkyCtl lacks, judged for SkyCtl's audience: the Sun, the Moon and the planets first, a phone at the telescope, a Raspberry Pi or Linux box doing the work. Deep sky and EAA (live stacking for viewing) are covered too, as SkyCtl's experimental second product. This is research for the owner; no issue is opened from it.

**How it was made.** SharpCap from its own manual for 4.1 (chapters 3 and 5 to 15), its features and Pro pages, and forum threads on its site and others (sources at the end). SkyCtl from `docs/guide/`, `docs/reference/hardware.md`, the roadmap, the plan to 1.0, the issue tracker and, where a doc was unclear, `web/src/i18n/en.json` and `crates/`. SharpCap's features are described in our own words. "Has" for SkyCtl means built and in the manual; where it has only run on the simulators, the evidence column says so.

**What could not be verified.** Which individual SharpCap features are Pro-only is listed by group on its Pro page and in its manual, not per control; the labels below follow those lists, and a few (the seeing monitor itself, the solar/lunar mosaic tools) are described differently in different places (the manual's Pro list names the seeing monitor; the Pro page names only the seeing-triggered capture; the developer said in the 4.1 beta that the mosaic tools needed no licence, the manual now lists them as Pro). The price (GBP 14 a year) is from the Pro page. The exact current SharpCap build and any change after the 4.1 manual were not found. Nothing here was run in SharpCap; this is from its documentation and its users' posts.

## The comparison

State: **has**, **partial**, **missing**, **not** (deliberately not, with the decision). "Sim only" means built and tested on the simulators, not on real equipment.

### Capture

| Feature | SharpCap | SkyCtl | Evidence |
|---|---|---|---|
| Raw video capture | SER (8 to 16 bit, per-frame times), AVI and WMV (8 bit), ADV for occultations | has (SER) | `guide/record.md` Format; AVI/WMV are compressed or 8-bit only, see "not to copy" |
| Still formats | PNG, FITS, TIFF, JPEG | partial: PNG and FITS, no TIFF or JPEG | `guide/record.md` Format |
| Stop by frames or time, repeated captures with an interval | yes, plus quick presets | has: frames and/or seconds, "every N s", repeats, back to back for a planetary time-lapse | `guide/record.md` What to record |
| Fast camera into RAM, dropped frames | a memory frame cache; dropped frames shown | has: RAM buffer, *Never lose frames* or *Keep camera speed* with a counted Drops cell | `guide/record.md` Format, `reference/capture-formats.md` |
| Region of interest, binning, high speed / USB controls | yes | has (ROI by drag on the picture, binning, USB bandwidth / traffic where the SDK has it) | `guide/camera.md` Frame size |
| Frame times | PC clock at delivery; GPS timing on a QHY GPS camera | has: exposure-start time in SER and FITS; no GPS | `guide/record.md` What time a file carries |
| Filename templates | user-defined names | not: fixed local-time names and a `catalog.json` ([ADR 0031](../adr/0031-name-files-in-local-time.md)) | `guide/record.md` |
| Seeing monitor (live sharpness graph) | yes; Pro list names it | missing live; partial after the fact: a seeing score, frames good and wobble per burst, *Best bursts*, *Stack the best N* | `guide/stacking.md` Seeing; `planethelper.seeing_later` in `en.json` |
| Seeing-triggered / filtered capture | Pro: start a capture when seeing passes a threshold, keep only frames above it, or keep the best ~10 % from memory until N frames | partial: *Best frames + stack* keeps the best share of each burst (video and stack); no trigger on seeing | `guide/recording-modes.md` |
| Lane / HDR recordings | not built in (the sequencer can change settings between captures) | has: + Prominence lanes, 2 to 6 HDR lanes with filters | `guide/record.md` |
| Sequencer, solar-system planner | Pro: filters, frame counts, flats per filter, repeats, park at the end; step editor with waits until a time or a sky event | partial: solar side has sequences, repeats, filters, lanes, home or power off at the end, but **no start at a clock time or an eclipse contact**; the deep-sky plans have start times, dawn and altitude ends (sim only) | `guide/record.md`; `guide/deep-sky.md` Night |
| Resume after a camera drop or restart | retries a failed hardware action once after a reconnect | has: a sequence carries on by itself, the tracker and guider resume | `guide/record.md` A sequence that carries on |

### Seeing the picture

| Feature | SharpCap | SkyCtl | Evidence |
|---|---|---|---|
| Histogram with clipping | yes; region-limited; log scale | has: per colour channel, planet-only histogram on the Planet profile, clipping per channel | `guide/camera.md` Exposure and gain |
| Exposure advice from sensor data ("smart histogram", "brain") | Pro, from its own sensor analysis; aimed at deep sky | partial: HCG and unity marks on the gain slider from the device catalog; the Planet helper picks region, exposure, gain and recording length (sim only) | `guide/camera.md` Planet helper |
| Sensor analysis (measure read noise, gain, full well) | yes, with export (Pro) | missing | none in `guide/` |
| Display stretch, auto-stretch | yes; auto-stretch is Pro | has: auto-stretch, brightness, contrast, gamma, invert | `displaycard.*` in `en.json` |
| Solar colourising of a mono picture | yes (display effect) | has: tint (H-alpha orange, deep red) | `displaycard.h_alpha_orange` |
| Highlight over-exposed pixels on the picture | yes | partial: clipping in the histogram and the status line, not marked on the picture | `app.the_picture_is_clipping_lower` |
| Show one colour channel, shift R and B for dispersion | yes (display effects) | missing | none in the Display card |
| Display-only frame averaging, noise blur, threshold, image boost | yes | missing | none in the Display card |
| Mask the over-exposed disc for prominences | yes (a processing option) | has: Prominence view, a software coronagraph sized from the Sun model, and the coronagraph lane | `guide/screen.md` Prominence view |
| Reticles | crosshair, circles, up to eight custom | has: crosshair, bullseye rings with size, rule-of-thirds grid | `displaycard.*` |
| Pixel value readout | yes | missing | none |
| Night (red) display | yes (F12) | has: the red theme | `DESIGN.md`, `guide/screen.md` |
| Two-monitor view | Pro | not needed: any number of browsers watch one box | architecture |

### Focus, calibration frames, processing

| Feature | SharpCap | SkyCtl | Evidence |
|---|---|---|---|
| Focus score for surfaces and planets | three surface scores and a history graph | has: a disc-interior score for the Sun, a limb-and-band score for planets, averaged per 2.5 s burst with an error band (score not tuned on real data) | `guide/camera.md` Focus assist |
| Star focus: FWHM, HFD, Bahtinov | multi-star FWHM, single star, Bahtinov | partial: HFR and FWHM of the stars; no Bahtinov analysis | `guide/camera.md` Star size |
| Autofocus with a focuser | Pro: a scan, curve fit, refocus later; also from the sequencer | has: surface sweep for Sun and planets with a finer pass, star sweep with HFR, autofocus every N frames in deep-sky plans (stars sim only) | `guide/camera.md` Focuser; `guide/record.md` |
| Focus offsets per filter | yes | has on the deep-sky screen (learned from autofocus runs, sim only); not on the solar screen | `guide/deep-sky.md` |
| Dark and flat capture | yes, flat auto-exposure, a dark library by settings | has: guided darks, flats and flat darks, masters only, automatic matching by camera, size, exposure, gain, offset, temperature, binning, filter, optical setup | `guide/camera.md` Flats, Darks |
| Live dark and flat applied to what is saved | Pro; dark and flat are applied to the saved frames | not: applied to the live view and the stacks only, recordings stay raw (design rule) | AGENTS.md "Raw data is the product" |
| Hot pixel removal, banding suppression, background and gradient removal, satellite trails | Pro processing options | missing (darks remove hot pixels in stacks); deep-sky extras | none |
| Planetary / solar / lunar live stacking with wavelet sharpening | Pro since 4.1 (2024): a stack builds on screen, multi-point, a percentage of the best frames, sharpening sliders, saved as 16-bit TIFF | partial: each burst is stacked on the box (multi-point, best share, dark and flat, colour as three planes) while recording continues and the stack is graded; no on-screen stack building frame by frame and **no sharpening** ("apply wavelets in your own tool") | `guide/stacking.md`, `guide/recording-modes.md` |
| Deep-sky live stacking | yes; Pro adds sigma clipping, dithering, comet mode, processing | partial: live stack on the deep-sky screen, star alignment with rotation, auto restart after a move or flip; no sigma clip, no drizzle; dither in plans (all sim only, deep sky off by default) | `guide/deep-sky.md` Live stack |
| ADC alignment | measure the red and blue offset from green; feature mode is Pro | missing | no match in code or guide |
| Collimation aid | experimental star-size contour across the field | missing; issue #562 is open (defocused star) | issue #562 |
| Stellar photometry | experimental, Pro | missing | none |

### Aiming, tracking, the mount

| Feature | SharpCap | SkyCtl | Evidence |
|---|---|---|---|
| Mount control | through ASCOM drivers (pad, rates, park, tracking rate, spiral search) | has, with its own drivers (ZWO AM3/AM5, iOptron, OnStep, Sky-Watcher, Celestron); pad, home, park, solar/lunar/sidereal rate; a spiral search only after a flip | `reference/hardware.md`; `crates/server/src/flipsearch.rs` |
| Go to the Sun, Moon, planets | the mount's Go to with a Sun warning | has: Go to Sun/Moon/planets, the Moon and planets looked at twice, a server-side Sun guard | `guide/aim.md` |
| Feature tracking on the camera picture | Pro: surface features (Sun, Moon) or centre of brightness (planets), through the mount, the camera's ST4 port or by moving the ROI | has: disc edge, full disc, a tapped feature, planet centroid; calibration per pier side; carries on in cloud up to 45 min; no ST4 port or ROI-shift tracking | `guide/track.md` |
| Click to recentre / drag the picture to move the mount | Pro: double-click to recentre after a plate solve; an experimental solar/lunar framing assistant moves the mount as the picture is dragged | missing on the picture (the pad only); deep-sky *Centre on* by plate solving (sim only) | `guide/aim.md`, `guide/deep-sky.md` |
| Solar and lunar mosaic planners | tiles over the disc (guided alignment on the limb; lunar can also plate solve), per-panel capture, backlash take-up, filters with focus offsets | missing for the Sun and Moon; the deep-sky mosaic (up to 5x5, plate-solved panels) exists, sim only | `guide/deep-sky.md` Mosaics; `crates/server/src/mosaic.rs` |
| Plate solving | external solvers (ASTAP, ANSVR and others); a built-in one near the pole | has: built-in with an index installer; hidden on the Sun profiles | `guide/plate-solving.md` |
| Annotate objects in the picture | names of stars and deep-sky objects after a solve | missing (listed "not built yet" for deep sky) | `guide/deep-sky.md` Live stack limits |
| Goto catalogue target, sky map | catalogue list and search | has: search, object card, sky map, own lists | `guide/sky.md` |
| Push-to help for a mount without Go to | Pro | missing | none |
| Polar alignment | two solved pictures near the pole; live correction is Pro | has on the deep-sky screen: three solved pictures, live error while adjusting (sim only) | `guide/polar-alignment.md` |
| Meridian flip | an experimental sequencer step | has: planned flip, search after the slew, calibration carried over; two real automatic flips | `guide/aim.md`; plan-1.0 #280 |
| Eclipse | none built in; a third-party generator writes SharpCap sequences | has: contact times at the site, checklist, eclipse chip, tracking through totality, rehearsal on the simulated camera (the real test is 2027-02-06) | `guide/more.md` Eclipse |

### Devices, platform, automation

| Feature | SharpCap | SkyCtl | Evidence |
|---|---|---|---|
| Cameras | about 13 vendor SDKs (ZWO, QHY, Player One, ToupTek-based brands, SVBony, Atik, Moravian, Starlight Xpress, Basler, FLIR, The Imaging Source and others), plus ASCOM and webcams | partial: ZWO, Player One, ToupTek, QHY (untested), SVBONY (untested) | `reference/hardware.md` |
| Standard device layers | ASCOM, ASCOM Alpaca and INDIGO over the network | not: issue #17 closed as not planned; Alpaca is too slow for planetary cameras (`windows-support-proposal-2026-12-24.md`); an Alpaca driver for mounts and focusers is listed there as its own decision | issue #17 |
| Focuser, filter wheel, rotator | through ASCOM | has: ZWO EAF, Gemini, QHY Q-Focuser; ZWO, ToupTek, Player One, QHY wheels; ZWO CAA rotator | `guide/camera.md` |
| Power boxes, dew controllers, USB switches | through ASCOM switch devices | missing; a camera's own anti-dew heater only | `guide/camera.md` Cooler |
| Flat cover | not listed | has: Gemini flip-flat | `guide/camera.md` |
| Scripting | Pro: Python (IronPython) inside the program | different: a documented HTTP API with safety tags, an event journal, an MCP server for agents | `reference/api.md`, `reference/agents.md` |
| Platforms | Windows only (x86; ARM through emulation) | Linux on a Pi or x86-64 (primary), experimental Windows | `guide/features.md` |
| Price, licence | free edition; Pro by yearly subscription | MIT, free | `LICENSE` |

## Gaps worth closing, ranked

Ranked by what a Sun, Moon or planet user at a phone would miss first. Size is rough: S is days, M a week or two, L more. "Fits" checks the design rules (one Sun model, never act on one measurement, raw data is the product, profiles grey not hide, phone first, Linux primary).

1. **Seeing on screen and recording on good seeing.** A live seeing number (a chip, and a graph in a card) from the same per-burst sharpness the focus assist already computes, and an option on a Sequence to start a burst only when the seeing is above a level the user sets (with a time-out so a bad day still records). SharpCap sells it as a Pro feature and its forum has threads asking for more of it (a loop, a duration instead of a frame count); how many users rely on it was not measured. SkyCtl already has the measures (focus burst score, per-burst seeing score). Size M. Fits: yes; it reads the picture and starts a recording, it moves nothing. Issue #680 already reserves a "seeing step" for the Planet helper.
2. **Start at a time, and at an eclipse contact.** The solar Record form cannot start at a clock time, and the eclipse page knows the contact times but cannot arm the HDR lanes for them. SharpCap users get this from a third-party sequence generator. With the annular eclipse of 2027-02-06 the test case, this has a date. Size S to M (the deep-sky plans already wait for start times). Fits: yes; it should show the armed start as a chip and in the status line, and never move the mount.
3. **Sun and Moon mosaics.** A full-disc H-alpha picture through a small sensor is the common reason solar users open SharpCap's mosaic tool. SkyCtl has the panel planner (`mosaic.rs`) and the guiding calibration that maps pixels to mount axes, but no disc-based tiling: plate solving cannot help on the Sun, so the panels must be placed from the limb and the calibration. Size L (alignment from the limb, panel order, settle and backlash per panel, a lane per panel, a Files view of the panels; stitching stays outside). Fits: yes, with care: every move goes through the guider's calibration and a confirmation; the Moon's terminator limits the limb fit (`roadmap.md` Known limitations).
4. **Move the mount by touching the picture.** Tap where the target should be, or drag the picture, and the mount moves by that many pixels through the guiding calibration. SharpCap has it as Pro click-to-recentre and an experimental framing assistant; on a phone it would replace many pad taps at high magnification. Size S to M. Fits: yes if it asks first, is limited to small moves, uses the calibration of this pier side, and is greyed (with the reason) without a calibration.
5. **A sharpened look at each stack.** Show a display-only sharpened version (wavelets or unsharp mask, a few presets) of a burst's stack in Files and as the live chip, so the user can judge focus and seeing at the telescope as SharpCap's planetary live stacking does. The FITS stays unsharpened. Size S to M. Fits: yes as display only (the raw-data rule allows display processing); on a Pi the cost must be measured next to a recording.
6. **ADC alignment aid.** For colour planetary cameras: measure how far the red and blue centres of the planet sit from green, live, while the user turns the corrector's levers. The planet centroid and the per-channel mosaic data exist. Size S. Fits: yes (Planet profile; greyed with a mono camera, with the reason).
7. **Small display aids.** Over-exposed pixels marked on the picture, one colour channel shown alone, a pixel-value readout under a finger. Size S each. Fits: yes, display only; the screen-is-fixed rule means they go in the Display card.
8. **Collimation aid** (issue #562, already open). Size M. Fits: yes for SCT and Newtonian planetary users.
9. **Power boxes and dew controllers.** A Pegasus-style power box or a dew controller is common in a field kit; SharpCap reaches them through ASCOM. Size M per device family (own drivers). Fits: only if a contributor has one to test; lower priority for a solar day.

## What not to copy, and why

- **ASCOM, Alpaca and INDIGO as the device layer.** Decided against (issue #17); SkyCtl talks to each device's SDK or protocol directly, and Alpaca's one-HTTP-request-per-image is far too slow for planetary frame rates. An Alpaca driver for mounts and focusers only is listed in the Windows proposal as its own decision; it is the one part that could make sense later.
- **AVI, WMV, JPEG output.** Compressed or 8-bit; recordings are raw SER or FITS ([raw data is the product](../../AGENTS.md)). TIFF for stacks could be added if users ask; it is not a gap for capture.
- **Filename templates.** File names are fixed local-time names with a `catalog.json` that explains each recording ([ADR 0031](../adr/0031-name-files-in-local-time.md)); free templates would break the folder rules the stacker and Files rely on.
- **Dark, flat or background correction written into saved frames.** SharpCap applies them before saving; SkyCtl keeps the recording raw and applies the masters in the live view and the stacks.
- **Python scripting inside the app.** The HTTP API with its safety tags and the MCP server do the same job without running user code in the process that owns the hardware.
- **Deep-sky processing extras** (sigma-clipped live stack, comet alignment, satellite trail removal, banding suppression, gradient removal, photometry, the sensor "brain"). They serve EAA and deep-sky users, not the Sun, Moon and planets; the deep-sky screen is experimental and keeps its stack as a display only. Revisit when deep sky leaves its flag.
- **Webcams (DirectShow, V4L2) and a push-to assistant.** Not planned (issue #17 for webcams); push-to serves mounts without Go to, which SkyCtl's tracking and guiding need anyway.
- **Two-monitor mode.** A second browser on the same box already does it.

## Where SkyCtl does better

Said plainly, and with the caveat that much of SkyCtl is tried on one owner's kit or on the simulators only:

- **A box, not a laptop.** It runs headless on a Pi or a Linux computer at the telescope and is used from a phone; SharpCap needs a Windows PC with a screen and is used at it (remote use means a remote desktop).
- **Solar tracking that survives cloud.** One Sun model with gating against jumps, guiding that carries on from the learned drift for up to 45 minutes and picks the Sun up again; SharpCap's feature tracking has a lost-tracking time-out.
- **Eclipses built in.** Contact times for the site, an eclipse chip that says what it believes, tracking through totality and a rehearsal on the simulator.
- **Lane recordings.** Prominence and HDR lanes with per-lane filters and a black disc drawn on the prominence stack from the stack itself.
- **Stacks made on the box while it records,** graded against the folder (dim, dark, soft, noisy, patchy), with a seeing score per burst and a *Stack the best N* across bursts, and a *Stack only* mode that is about a hundred times smaller on disk.
- **Calibration that matches itself.** Masters only, chosen per recording by camera, size, exposure, gain, offset, temperature, binning, filter and optical setup, with the reason written in the stack.
- **Recovery.** Sequences resume after a camera drop or a restart, the RAM buffer accounts for every dropped frame, the box watches its power and stops a recording cleanly before a battery runs flat.
- **Open and scriptable.** MIT licence, no subscription; a documented API with safety tags and an MCP server.

## Sources

SharpCap's own pages (read 2026-12-25):

- Features list: https://www.sharpcap.co.uk/sharpcap/features
- Pro features and price: https://www.sharpcap.co.uk/sharpcap/sharpcap-pro/sharpcappro
- Manual 4.1, table of contents: https://docs.sharpcap.co.uk/4.1/
- Requirements and the Pro list: https://docs.sharpcap.co.uk/4.1/3_InstallationandGettingStarted.htm
- Cameras and capture: https://docs.sharpcap.co.uk/4.1/5_ControllingCameras.htm
- Histogram, focus, live stack, seeing monitor, ADC, collimation: https://docs.sharpcap.co.uk/4.1/6_GettingGoodImages.htm
- Display stretch and effects: https://docs.sharpcap.co.uk/4.1/7_ControllingtheDisplayedImage.htm
- Reticles, pixel readout, photometry: https://docs.sharpcap.co.uk/4.1/8_GettingInformationfromtheImage.htm
- Polar alignment: https://docs.sharpcap.co.uk/4.1/9_PolarAlignment.htm
- Plate solving, recentre, framing assistant, feature tracking: https://docs.sharpcap.co.uk/4.1/10_FindingIdentifyingandFramingTargets.htm
- Planners, mosaics, sequence editor: https://docs.sharpcap.co.uk/4.1/11_AutomatedImaginginSharpCap.htm
- Mount, focuser, wheel, rotator, switches, remote hardware: https://docs.sharpcap.co.uk/4.1/12_TelescopeHardwareControl.htm
- Dark, flat and other processing: https://docs.sharpcap.co.uk/4.1/13_ImageProcessinginSharpCap.htm
- Command line, shortcuts, scripting: https://docs.sharpcap.co.uk/4.1/15_AdvancedTopics.htm

Forums and others:

- Planetary live stacking, the developer's announcement and users' reports: https://forums.sharpcap.co.uk/viewtopic.php?p=40504
- Moon mosaic planner (beta, licence note): https://forums.sharpcap.co.uk/viewtopic.php?p=35848 and https://forums.sharpcap.co.uk/viewtopic.php?p=40626
- Solar mosaic tool and tracking rate: https://forums.sharpcap.co.uk/viewtopic.php?p=42936
- Seeing-threshold capture and its limits: https://forums.sharpcap.co.uk/viewtopic.php?p=42952 and https://forums.sharpcap.co.uk/viewtopic.php?p=9078
- A third-party eclipse sequence generator for SharpCap Pro: https://linuxkidd.github.io/SharpCap-Eclipse-Sequencer
- SharpCap and FireCapture compared by users: https://stargazerslounge.com/topic/381607-any-experiences-with-firecapture
- Solar flats in SharpCap, users' advice: https://app.astrobin.com/forum/topic/230410/astrosharp-ltd-sharpcap/advice-on-capturing-effective-flat-frames-in-sharpcap
