# Updates, going back, pin and notes: design (2026-12-29)

The design, accepted by the owner on 2026-12-29. The decision text is [ADR 0098](../../adr/0098-updates-go-back-pin-and-notes-from-the-app.md) (Accepted). These boards are what each built screen is compared with (1440 and 390 wide).

The owner's request (2026-12-29): a button in the app to look for updates and install one, to go back to an earlier published version, to pin a version and to write a note on one; the same in the Windows and macOS apps; an advertised feature, because an ASIAIR has no way back when an update spoils the night.

## The screens

Drawn in the approved language (DESIGN.md; the Settings dialog as in [mockups-imager-2026-12-26](../mockups-imager-2026-12-26/)), night theme, desktop at 1440 and phone at 390. Every version after 1.0.0-beta4, every date in January 2027 and every note is invented; the story is the same on every board (the box ran 1.0.0, then 1.0.1; 1.0.2 is published on 13 Jan).

| Board | State |
|---|---|
| [u01](u01-up-to-date-desktop.png) | Up to date, with the version list and the editor of the running version |
| [u02 desktop](u02-available-desktop.png), [u02 phone](u02-available-phone.png) | Update available: "In short" and "Before you update" from the release notes, what an update does |
| [u03](u03-confirm-desktop.png) | Install asks once |
| [u04](u04-installing-desktop.png) | Installing: the steps, the update lock |
| [u05](u05-restart-phone.png) | Restart on a phone: the page waits, reloads itself, says "Updated to 1.0.2" |
| [u06 desktop](u06-failed-desktop.png), [u06 phone](u06-failed-phone.png) | 1.0.2 did not start: the box went back to 1.0.1 and the settings by itself |
| [u07](u07-pinned-desktop.png) | Pinned: still looks, Install greyed with the reason |
| [u08 desktop](u08-versions-desktop.png), [u08 phone](u08-versions-phone.png) | The version list with notes, Marked good, and Go back |
| [u09](u09-go-back-desktop.png) | Go back: which settings (the copy from when that version was left, or today's) |
| [u10](u10-offline-phone.png) | Offline in a field: when it last looked; kept versions still installable |
| [u11 desktop](u11-recording-desktop.png), [u11 phone](u11-recording-phone.png) | A recording runs: actions greyed with the reason, notes still editable |
| [u12](u12-windows-desktop.png) | The Windows app: the same page; installs by its own signed updater; going back needs internet |
| [u13](u13-status-corner.png) | The status bar's version corner in each state |

Regenerate: `python3 src/gen.py && SKYCTL_WEB=<a checkout's web/ with node_modules> node src/render.mjs` (Playwright's Chromium from `PLAYWRIGHT_BROWSERS_PATH`).

## What was checked (2026-12-29)

- **Old versions are installable from apt today.** `https://apt.skyctl.app/dists/stable/main/binary-arm64/Packages` (and amd64) lists 19 versions of `skyctl`, 0.25.0-1 to 1.0.0~beta4-1, two revisions of each driver package and the colour package; `apt-repo.yml` builds it from every GitHub release (`gh release list --limit 300`). `pool/...` answers 302 to the release asset, which answers (checked 0.25.0, 0.30.0, 1.0.0-beta4). `InRelease` is signed.
- **Downgrade, in a Debian 13 arm64 container** (`docker run debian:trixie`): beta4 installed with its drivers and colour package; `apt-get install --allow-downgrades --no-remove skyctl=1.0.0~beta3-1` downgraded the app alone, drivers kept. `skyctl=0.30.0-1` was refused (the drivers `Breaks: skyctl (<< 0.30.1)` would have to go). A kept `.deb` installed with the network blocked. `apt-get download` works unprivileged (26.3 MB, beta3 arm64). `apt-get update` for the SkyCtl source alone: about 0.6 s online; offline about 7 s with warnings and **exit 0**.
- **Hold:** `apt-mark hold skyctl` makes `apt-get upgrade` keep it back; an explicit `apt-get install skyctl=<ver>` still changes it.
- **Settings read by an older build:** unknown keys are kept (the file is merged), but a section with a value the older build cannot parse falls back to its defaults (`from_value(..).ok().unwrap_or_default()`, e.g. `boxinfo::load`, the power outputs), so a copy before each update is needed.
- **Tauri v2 updater** (its documentation): runtime endpoints from Rust only; `version_comparator` is how to allow a downgrade; the signature cannot be disabled; Windows exits during install. The NSIS `allowDowngrades` defaults to true and our config leaves it. Each release since 0.36.0 (Windows) and 0.37.0 (macOS) has its own `latest.json` / `latest-macos.json` naming its signed installer, so any of them can be the endpoint.
- **Nightbase:** one 6 GiB root, no second slot (`docs/flavour-rpi.md`); never booted.
- Side finding: the `skyctl` package's `postinst` calls `adduser` without depending on it (a minimal Debian 13 container fails the first install with exit 127).

## Open questions (one at a time, each with a recommendation)

1. **Where it lives.** A new Settings section *Updates* (group Place and computer), and the status bar's version corner becomes a button with a short badge (available, installing, went back, pinned); no dot on the gear. **Recommended: yes, both.**
2. **Look by itself.** Once a day, only when the box has internet, it looks and says what it found; it never installs by itself. **Recommended: on by default.**
3. **Settings when going back.** Default to the copy taken when that version was left (with the list of what is undone), with *Today's settings* as the other choice; today's are always copied first. **Recommended: the old copy by default.**
4. **Automatic way back.** On a Linux box, a new version that does not answer within 4 minutes (or whose camera thread or service dies in its first minute) is replaced by the previous one, with its settings, without asking; on Windows and macOS the app asks. **Recommended: yes, automatic on Linux; ask on the desktop.**
5. **What a pin holds.** The app together with its camera-library and sky-picture packages (the set that was known good), not the app alone. **Recommended: the whole set.**
6. **How far back.** Only versions that have this page (from the first release that ships it, planned 1.0.0), so you can always come forward again from the page; older ones get a link to the manual's terminal steps. **Recommended: yes, from that release on.**
7. **Kept installers.** Linux boxes keep the last three versions that ran plus every version marked good (about 27 MB each), so going back works without internet; the desktop apps keep none and download when going back. **Recommended: three plus the good ones on Linux; none on the desktop for 1.0.**
8. **Release notes in a fixed shape.** Every release note starts with `## In short` (three lines at most) and, when needed, `## Before you update`; a docs check enforces it, and these lines are what the page shows. **Recommended: yes, from the next release.**

## Implementation slices (after the decisions)

Each slice is one pull request; simulators and containers only until a Pi run is agreed.

1. **U1, the history and notes (no root):** `updates/history.json` in the state folder (note, Marked good, facts recorded by the server: installed, left, hours, sessions, recordings, crashes), routes `GET /api/updates` (`read`), `PUT /api/updates/versions/:version` (note, good; `settings`); the Settings section with the version list and the editor; the status bar corner as a button. Release-notes shape and its docs check; the package installs `release-notes/`.
2. **U2, looking (Linux):** the `skyctl-update-helper` crate with the `refresh` verb only, its unit and polkit rule (`skyctl-user`), `POST /api/updates/check` (`settings`), the daily look (switch in the section), offline detection from apt's output, the notes cache from `notes/<version>.md`. Site workflow: publish `notes/`, paginate the release list, never delete a release from 1.0.0 on (a check).
3. **U3, installing (Linux):** verbs `install`, `pin`, `unpin`, `boot-check`; the request schema; settings copy, kept sets, apt with `--no-remove`, the health check and the automatic way back; the update lock in the engine's status; routes `POST /api/updates/install` and `POST /api/updates/go-back` (`security`, Idempotency-Key, audit; 409 with the busy reason), `PUT /api/updates/pin` and `DELETE /api/updates/pin` (`security`), `GET /api/updates/progress` (`read`). The page's reconnect overlay. New routes in `api-routes.json` and the OpenAPI copy.
4. **U4, the desktop apps:** the shell watches the request file; per-version endpoint and exact comparator; settings copy of the app folder; pin in the shell; ask to go back when the new version does not answer; the version list from the GitHub releases that have the platform's updater file.
5. **U5, tests and docs:** helper unit tests with fake `apt-get`/`dpkg`; container tests in CI (Debian 12, Ubuntu 22.04 and 24.04 like the install tests: install, go back, refusal below 0.30.1, hold, offline, a kill during `dpkg` then `boot-check`); browser tests of every state above against a simulated helper (`SKYCTL_UPDATE_SIM`); the Windows and macOS workflows rehearse a go-back to the previous release with the throwaway key; `docs/guide/updating.md`, `windows.md`, `macos.md`, `docs/reference/api.md`, a tour glossary entry; hardware-checklist rows (health-check timing on a Pi 4 and a CM4, a power cut during an install).

## For the landing page and the manual (true once U1 to U4 are built; not to be published before)

> **Updates you can undo.** SkyCtl looks for updates and installs one when you press the button, never on its own, and never during a recording. If a new version does not start, the box goes back to the one you had, with your settings. If it starts but you do not like it, pick any earlier version from the list (the ones you marked good come first), and keep a note on each: "great on the 29 December session", "the flip went wrong".
>
> Pin a version for an important weekend and nothing, not even `apt upgrade`, changes it. On a Raspberry Pi or a SkyCtl OS box, the last versions you used stay on the box, so going back works in a field with no internet.
