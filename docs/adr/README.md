# Architecture Decision Records

Decisions that shape RustFlare, in [MADR](https://adr.github.io/madr/)-style short form.
Add a new record by copying [`template.md`](template.md) to the next number. Never rewrite
an accepted record: supersede it with a new one and link both ways.

The UI decisions (0003, 0021, 0022, 0028, 0029, 0045, 0046) are gathered, with the patterns they led to, in [UI guidelines](../project/ui-guidelines.md).

| # | Title | Status |
|---|-------|--------|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-rust-workspace-and-vidoxide-reuse.md) | Rust workspace; port (not fork) Vidoxide code | Accepted |
| [0003](0003-web-ui-react-vite.md) | Web UI: React + Vite + TypeScript, served by the Rust binary | Accepted |
| [0004](0004-engine-actor-and-transport.md) | Single engine thread, REST + WebSocket + MJPEG | Accepted |
| [0005](0005-hardware-abstraction.md) | `Camera` / `Mount` traits, drivers, simulators | Accepted |
| [0006](0006-playerone-via-vendor-sdk.md) | Player One cameras via the vendor SDK, not V4L2 | Accepted (verified on a real Apollo-M MINI) |
| [0007](0007-zwo-mount-serial-driver.md) | ZWO mount: direct serial protocol, solar rate, guide-rate fix | Accepted (run on a real AM3) |
| [0008](0008-solar-tracking-and-guiding.md) | Tracking modes, automatic calibration, pulse guiding | Accepted |
| [0009](0009-capture-formats-and-flats.md) | SER for sequences, PNG for stills, automatic flats | Accepted |
| [0010](0010-debian-package-and-updates.md) | Debian package, GitHub Releases (the updater part is superseded by 0017) | Accepted |
| [0011](0011-storage-selection-and-safety.md) | Storage selection and safety (USB drives, FAT32) | Accepted |
| [0012](0012-burst-capture-and-ram-buffer.md) | Burst capture through a RAM buffer | Accepted |
| [0013](0013-partial-disc-first-tracking-and-optics.md) | Partial-disc-first tracking, Otsu detection, optics | Accepted |
| [0014](0014-zwo-asi-cameras.md) | ZWO ASI cameras via a run-time loaded vendor library | Accepted |
| [0015](0015-ble-mount-transport.md) | Bluetooth LE transport for the ZWO mount | Accepted (verified on a real AM3) |
| [0016](0016-optional-https-and-password.md) | Optional HTTPS (private CA) and password (HTTPS removed 2026-12-14, the password stays) | Accepted |
| [0017](0017-no-updater.md) | No updater: debs and the signed apt repository | Accepted |
| [0018](0018-storage-by-uuid.md) | Remember the capture drive by its UUID | Accepted |
| [0019](0019-shared-frame-ring.md) | One shared frame ring for capture, raw writing and stacking | Accepted |
| [0020](0020-ioptron-mount-driver.md) | iOptron mount driver (CEM70 series, HAE69C) | Accepted (a real HAE69C connected; guiding and Go to Sun not yet) |
| [0021](0021-use-profiles.md) | Use profiles: what is imaged, grey out with a reason, never hide | Accepted (simulators only) |
| [0022](0022-fixed-view-and-overlay-chips.md) | A fixed view: the page never scrolls, messages sit on the picture | Accepted |
| [0023](0023-mount-site-and-time-sync.md) | The mount's own site and time: read back, compare, send | Accepted |
| [0024](0024-file-layout-and-calibration-catalog.md) | A self-describing file layout, a calibration library per camera and a catalog per folder | Accepted (step 1 built) |
| [0025](0025-focuser-and-the-focus-tab.md) | A focuser trait, a Focus tab, a position per optical setup, no moves while recording, a sweep autofocus | Accepted (simulators only) |
| [0026](0026-eclipse-mode-and-the-trace.md) | Eclipse mode (auto, off, force), a start rule, the ephemeris as a gate and a prior, and a debug trace collected by itself | Accepted (simulators only)
| [0027](0027-api-description-and-agents.md) | The Pi serves an OpenAPI description with a safety tag on every operation, and an MCP server built on it offers read and debug by default | Accepted (tried on the Pi read-only; no real MCP client yet) |
| [0028](0028-controls-on-the-picture.md) | Mode switch, record control, slew pad and Go to card sit on the picture; every card closes the same way and only one is open | Accepted for trial (not yet tried on a phone at the telescope or on a real mount) |
| [0029](0029-rail-and-floating-cards.md) | A rail beside the picture holds the panel and tool icons; panels are cards that float on a stage and never cover the tab panel or the status line | Accepted for trial |
| [0030](0030-confirm-our-own-stops-never-interfere.md) | Confirm the stops we send (resend a dropped one), never interfere with a move that is not ours | Accepted (mock ports and simulators only) |
| [0031](0031-name-files-in-local-time.md) | Name files and day folders in the Pi's local time, no `Z`; metadata stays UTC; old `Z` names are never renamed | Accepted |
| [0032](0032-messages-in-the-status-bar-live-state-on-the-bar.md) | Messages live in the status bar, live state on the recording bar | Accepted (simulators only) |
| [0033](0033-keep-only-the-master-of-flats-and-darks.md) | A flat or dark is kept as its 32-bit float master FITS only; the frames are deleted once the master is saved and read back, unless a setting keeps them; the migration of older ones runs only on request | Accepted (simulators and unit tests only) |
| [0034](0034-persistent-sequences.md) | A sequence is a plan on the app's own disk and carries on after a drop or a restart | Accepted (simulators only) |
| [0035](0035-size-the-buffer-once-and-bound-the-stacker.md) | Size the RAM buffer once per sequence for at least two bursts, say so up front when it cannot, release rings, bound the stacker's memory | Accepted (simulators only) |
| [0037](0037-guiding-calibration-keeps-its-pier-side.md) | The saved guiding calibration keeps the side of the pier it was made on; a restart on the other side turns it over when a flip explains it and refuses it otherwise | Accepted (simulators and unit tests only) |
| [0040](0040-switch-the-cooler-off-at-once.md) | Switching a camera's cooler off is immediate: the gradual warm-up is removed, not made a setting | Accepted (simulators only) |
| [0045](0045-rotators.md) | Rotators (ZWO CAA): the wheel's pattern, the sky angle offset kept per serial number, no moves during a recording, a rail button only while one is connected | Accepted (simulated rotator and a mock library only) |
| [0046](0046-cards-float-over-the-page-with-a-left-handle.md) | Cards float over the whole page: the title, Close and the drag handle in a strip at their left edge, one shared container, kept in the room between the header and the tab bar | Accepted (simulators and a browser only) |
| [0044](0044-filter-names-belong-to-the-wheel.md) | Filter names and the slot count are saved per wheel, under its serial number (else `driver/name`); the old single set goes to the first wheel opened | Accepted (simulated wheels and mock libraries only) |
| [0043](0043-bundle-zwo-sdk-libraries.md) | ZWO's SDK libraries (cameras, EFW, EAF) ship in the .deb in /opt/rustflare/lib, searched after the RUSTFLARE_*_LIB override and before the system; ToupTek is not bundled (no licence text), Player One's wheel library is kept for a driver | Accepted (loader and package tested without hardware; the ASI462MM ran with SDK 1.42 on a Pi 5) |
| [0042](0042-filter-per-recording-and-per-lane-and-flats-by-filter.md) | A filter per recording and per lane (the wheel turned and read back before the first frame, the turn not counted), the filter in the notes, FITS and file names, flats that belong to a filter (darks do not), kept by the persistent plan | Accepted (simulated wheel only) |
| [0041](0041-stack-colour-recordings-as-three-planes.md) | Colour (Bayer) recordings are stacked as three planes: dark and flat on the mosaic (flat per photosite position), ranking and alignment on its 2x2 means, only the kept frames debayered (bilinear) and shifted by sub-pixel amounts; luminance for the measures and the grade | Accepted (synthetic mosaics and unit tests only) |
| [0036](0036-grade-stacks-against-their-folder.md) | Measure every stack once (header and manifest), grade it against the other stacks of its folder when listed, backfill by the stacker at low priority | Accepted (simulators and synthetic stacks only) |
| [0038](0038-toupcam-cameras-and-filter-wheels.md) | ToupTek cameras through libtoupcam loaded at run time; a filter wheel device (trait, crate, engine, FITS `FILTER`), first driver the ToupTek EFW | Proposed (tried on one ToupTek 290M and one EFW) |
| [0039](0039-flat-cover-device.md) | A flat cover device (trait, crate, engine, routes), first driver the Gemini flip-flat | Proposed (tried on one Gemini flat panel Pro) |
| [0048](0048-turn-recordings-over-after-a-flip.md) | Turning recordings (and optionally the live view) over 180 degrees after a meridian flip that turned the mount over, off by default; the stacker turns a turned burst's dark and flat with it | Accepted (simulators, synthetic stacks and unit tests only) |
| [0049](0049-the-guider-raises-its-own-pulse-speed-when-pulses-saturate.md) | The guider raises the speed of an axis by itself when its pulses are cut short by the longest allowed pulse twice in a row (ceiling the fast speed, at most 0.9), and lowers it again when they fit; the divergence rules are unchanged | Accepted (simulators and unit tests only) |
| [0050](0050-seeing-per-burst-and-stacking-the-best-bursts.md) | The seeing of each burst (the best frames' detail, the good frames, the wobble) from the stacker's own ranking, a ranking of bursts in Files and the best N stacked together as one list of frames | Accepted (synthetic bursts only) |
| [0051](0051-software-limits-for-mount-positions-per-optical-setup.md) | Software limits for mount positions, per optical setup (minimum altitude, hour angle per pier side, zones), off by default: target refusal, path check, pad stop margin, tracking warning; a second line, never a replacement for the mount's own limits (issue #430) | Proposed (design only, nothing built; the owner decides the open questions first) |
| [0052](0052-no-device-call-may-block-the-engine-without-a-deadline.md) | No device call may block the engine without a deadline: serial ports opened non-blocking with a timeout, an engine heartbeat that the HTTP side reads (`status.engine_stalled_s`), a status-bar message while it stalls; vendor SDK calls are the listed exception | Accepted (pty pairs and mocks only) |
| [0053](0053-translate-the-interface-by-key-and-let-the-server-send-keys.md) | The interface is translated by key with a small hand-written lookup (no i18next), `en` as source and fallback, flat JSON per language, English terms marked in the string; the server stays English and sends a key and parameters next to its text (additive), the page translates by key; the language is kept in the browser | Accepted (simulators and unit tests only) |
| [0054](0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md) | An event journal with a position (`seq`, a server `epoch`, a ring of 2000 events and `events.jsonl` as the long memory), `GET /api/events?since=`, `resume`/`event`/`gap` messages on the WebSocket and `status.event_head`, so a client that was away can catch up; the status stays a latest-wins snapshot; the page lists what it missed in the status bar and dims old values | Accepted (simulators, unit tests and a cut WebSocket in the browser only) |
| [0055](0055-qhy-cameras-filter-wheels-and-focuser.md) | QHY cameras, filter wheels and focuser: `libqhyccd` loaded at run time and bundled WITHOUT a licence text (the owner's decision, removal path recorded), firmware uploaded by the app with the library's own call (udev + fxload as the fallback), the library's default cooler behaviour left alone and the app writing no cooler value (stage A reads, stage B adds the user's control with the one-second keep-alive only while the user has the cooler on), the filter wheel through the camera, the CFW3 and the Q-Focuser over serial, large frames | Accepted (stage A built, fake library only; stages B to E planned) |
| [0056](0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) | Box-level settings (box, security, language, site and clock, storage, power, advanced, help and records) live in a Settings modal opened by a gear in the header: a two-level sheet on a phone, a dialog on a wide screen, at the route `#settings/<section>`; sections are registered by name so a deep-sky UI shares the shell; the gear opens during a recording and greys what would disturb it; one badge, one meaning; More keeps the imaging session; supersedes the "No settings" header rule |
