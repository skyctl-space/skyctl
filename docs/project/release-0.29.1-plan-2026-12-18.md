# Plan for release 0.29.1 (written 2026-12-18)

The plan for everything in the next release, so nothing is dropped. It is a list kept by hand; the issues and the board stay the source of truth for each item, and [plan-1.0.md](plan-1.0.md) is the map. Every number and state below was checked with `gh` on 2026-12-18 (main at 64790e4d); where something was not checked it says so. Nothing here is a decision the owner has not made: the open questions are listed at the end.

**Why a 0.29.1.** 0.29.0 (published 2026-12-18 00:36 UTC) has two known problems: Home, Go to and Park can turn a Sky-Watcher Wave 150i at full Go to speed ([#678](https://github.com/skyctl-space/skyctl/issues/678)), and the arrow keys in the Files picture viewer also moved a connected mount ([#767](https://github.com/skyctl-space/skyctl/issues/767)). The second is fixed on main; the first has a fix pull request that is not merged yet.

## 1. What is in 0.29.1

Everything merged on main after v0.29.0 (29 pull requests when checked) plus the five open pull requests, once merged. "Hardware" says what has been seen on a real device; "simulators only" means exactly that.

| Item | Title | State | Next step, owner | Risk | Hardware |
|---|---|---|---|---|---|
| [#775](https://github.com/skyctl-space/skyctl/pull/775) for [#678](https://github.com/skyctl-space/skyctl/issues/678) | SAFETY: Sky-Watcher Go to and Home send the speed field 0 again (the 0.27.0 bytes); Go to top speed switched off | open, auto-merge on, CI failed in browser tests parts 1 and 3 (not examined) | a coding agent looks at the two failed shards (debug locally with Colima first) and re-runs; then it merges | high if it slips (a mount that does not stop); the change is small | mock Wave 150i boards and simulators only; never run on a real mount |
| [#778](https://github.com/skyctl-space/skyctl/pull/778) | UI review fixes (the Haiku findings): flip message with no mount, Polar alignment row greyed, plate-solving optics line, reconnect text, two labels, Box mode hint | open, auto-merge on, CI had not finished when read | wait for CI | low | simulators only (browser tests) |
| [#779](https://github.com/skyctl-space/skyctl/pull/779) for [#734](https://github.com/skyctl-space/skyctl/issues/734) | Remote access: the HTTPS-off message names the published host name and the ways to change it | open, auto-merge on | wait for CI | low | a stand-in tailscale and simulators only |
| [#780](https://github.com/skyctl-space/skyctl/pull/780) | DATE-OBS and the SER stamps are the start of the exposure (UTC) | open, auto-merge on | wait for CI; then check against the logs on the Pi (see section 6) | medium: it changes what a time stamp in the stacker's input means | simulators and unit tests only |
| [#781](https://github.com/skyctl-space/skyctl/pull/781) for [#513](https://github.com/skyctl-space/skyctl/issues/513) | Files: delete a whole day folder (strong guard rails), stop listing empty ones | open, auto-merge on | wait for CI; the owner reads the guard rails before a release (it deletes data) | medium: a delete; guarded to dated folders, refused while anything is capturing or stacking | simulators only |
| [#745](https://github.com/skyctl-space/skyctl/pull/745), [#746](https://github.com/skyctl-space/skyctl/pull/746), [#747](https://github.com/skyctl-space/skyctl/pull/747) | Moon calibration text and limb radius; one Aggressiveness slider; guiding comes first (thread priority, late-frame count, stacker yields) | merged 2026-12-18 | none | medium: #747 changes thread priorities | tried on the real ASI533MC Pro and mount on the Moon night of 2026-12-17 (local build `fb1be15b`): the guide error while writing a 300-frame recording fell from 247 px to 97 px mean; not checked on the Sun |
| [#752](https://github.com/skyctl-space/skyctl/pull/752), [#755](https://github.com/skyctl-space/skyctl/pull/755), [#756](https://github.com/skyctl-space/skyctl/pull/756), [#754](https://github.com/skyctl-space/skyctl/pull/754) | SIGTERM runs the shutdown; a loading page does not re-send its exposure; the auto-stretch survives a restart; the api_shapes test waits for a frame | merged | none | low | simulators only; the problems were seen on the real Pi on 2026-12-17 and the fixes were not tried there |
| [#758](https://github.com/skyctl-space/skyctl/pull/758), [#759](https://github.com/skyctl-space/skyctl/pull/759) | Plate solve: star count in the failure, no pointless whole-sky search, small-field warning; polar alignment from plate solves | merged | the owner on a clear night (see section 6) | medium: polar alignment moves the mount through four positions | simulators only; the plate solve has never solved on a real sky at these focal lengths |
| [#744](https://github.com/skyctl-space/skyctl/pull/744) | Mount: park, unpark and set park position (#718, ADR 0074) | merged | the owner at the mount by day, with no Sun risk (hardware checklist, seam and sky, sections 10 and 11) | medium: new mount commands | simulators only; the commands are from ZWO's protocol and INDIGO, never sent to a real mount by us |
| [#769](https://github.com/skyctl-space/skyctl/pull/769) for [#767](https://github.com/skyctl-space/skyctl/issues/767) | Slew pad: arrow keys only while the pad is open and visible | merged | the owner, supervised, on a real mount (hardware checklist, Controls on the picture) | low, but a safety item | browser tests only |
| [#770](https://github.com/skyctl-space/skyctl/pull/770) for [#511](https://github.com/skyctl-space/skyctl/issues/511) | Packaging: only a first install picks the service account; the polkit rules follow `skyctl-user` | merged | the owner (or the contributor) on a real Pi, upgrade from a sudo login (hardware checklist row added) | medium: package scripts | a shell test with fake commands only |
| [#738](https://github.com/skyctl-space/skyctl/pull/738), [#740](https://github.com/skyctl-space/skyctl/pull/740), [#748](https://github.com/skyctl-space/skyctl/pull/748), [#749](https://github.com/skyctl-space/skyctl/pull/749), [#750](https://github.com/skyctl-space/skyctl/pull/750), [#751](https://github.com/skyctl-space/skyctl/pull/751), [#776](https://github.com/skyctl-space/skyctl/pull/776) | Sky map: the pack from a skyview release asset, disc sizes from the ephemeris, `.webp`, skyview 0.1.0-beta.3, Moon and planet pictures, DSS2 colour tiles, ADR 0075 | merged | the real-phone pass (section 3) | medium: new files in the package (the colour tiles are optional in the build) | simulators and browsers only; not looked at on a real phone |
| [#743](https://github.com/skyctl-space/skyctl/pull/743), [#736](https://github.com/skyctl-space/skyctl/pull/736) | Remote access copy and invite a friend; the eclipse outline keeps the disc's radius and a blind frame ends a guide pulse | merged | none | low | simulators only |
| [#739](https://github.com/skyctl-space/skyctl/pull/739), [#741](https://github.com/skyctl-space/skyctl/pull/741), [#742](https://github.com/skyctl-space/skyctl/pull/742), [#757](https://github.com/skyctl-space/skyctl/pull/757), [#763](https://github.com/skyctl-space/skyctl/pull/763), [#764](https://github.com/skyctl-space/skyctl/pull/764), [#765](https://github.com/skyctl-space/skyctl/pull/765), [#768](https://github.com/skyctl-space/skyctl/pull/768) | Deep sky behind `SKYCTL_DEEPSKY=1`: the panels, several filters in turn, re-centre, a night that ends by itself, autofocus on stars, glossary and browser spec | merged | none for the release (off by default) | low for solar users (a switch); the night code itself is unproven | simulators only (hardware checklist, seam and sky, sections 12 to 15) |
| [#753](https://github.com/skyctl-space/skyctl/pull/753), [#777](https://github.com/skyctl-space/skyctl/pull/777) | Docs: the Moon night debrief; CI duration measured | merged | none | none | not applicable |

Held and never merged in this release: [#663](https://github.com/skyctl-space/skyctl/pull/663) (spike P probe) and [#664](https://github.com/skyctl-space/skyctl/pull/664) (PR 22c, real-length guide pulses), both drafts that wait for a field test. [#628](https://github.com/skyctl-space/skyctl/pull/628) (the 0.27 CI run) is closed.

**Not checked:** which of the merged pull requests have their hardware-checklist rows (rows are confirmed for #767, #511, #744, #759, the guider priority; not looked for #752, #755, #756, #758).

## 2. What is NOT in 0.29.1

Goes to 0.29.2 or 0.30, on the owner's order. Sizes are my estimate (S under a day, M a day or two, L more) and not a commitment.

**The sky map to 1.0** (the owner's list of 2026-12-18; the order below is mine, to be confirmed):

| # | Item | Size | Needs hardware |
|---|---|---|---|
| 1 | Release what is on main (this release carries most of it) | S | no |
| 2 | The time slider on the map | M | no |
| 3 | The map's Frame button | M | a phone to try it |
| 4 | A pass on a real phone and an iPhone Home Screen app (hardware checklist, seam and sky, section 7) | S | a real phone |
| 5 | Close the paper issues [#650](https://github.com/skyctl-space/skyctl/issues/650) to [#658](https://github.com/skyctl-space/skyctl/issues/658) (all open on 2026-12-18; [#657](https://github.com/skyctl-space/skyctl/issues/657) is the pinned skyview checksum and provenance check in CI and `build-deb.sh`, real work) | S to M | no |
| 6 | The two skyview issues #36 (security review checklist) and #23 (the wasm size budget), both open on 2026-12-18 | S to M | no |
| 7 | Check that a coordinate Go to flips like the others | S | a real mount, or the simulators first |
| 8 | Check that a catalogue star solves | S | a clear night (a plate solve on a real sky has never worked here) |
| after 1.0, optional | Comets and satellites feed, events | L | no |

**Other work not in this release**

- The restart memory: [#771](https://github.com/skyctl-space/skyctl/issues/771) (a restart forgets the tracker anchor, binning and region, Still mode, the session log and the power-off action; [#756](https://github.com/skyctl-space/skyctl/pull/756) only kept the auto-stretch). Open.
- Planet guiding: [#773](https://github.com/skyctl-space/skyctl/issues/773) (its own Aggressiveness range and dead band; Saturn's error grew from 5 to 59 px). Open.
- The Moon outline on a partial Moon: [#772](https://github.com/skyctl-space/skyctl/issues/772) (about 4 arcmin off; [#107](https://github.com/skyctl-space/skyctl/issues/107) stays closed with a pointer here). Open, needs the Moon night without the multiplier.
- The Aggressiveness checks (levels 70, 15 and 0, and 100 against the rest on a planet): [#774](https://github.com/skyctl-space/skyctl/issues/774). Needs the next Moon night.
- Spiral search at a long focal length: [#601](https://github.com/skyctl-space/skyctl/issues/601) (not scheduled).
- Collimation aid: [#562](https://github.com/skyctl-space/skyctl/issues/562) (backlog, after the deep-sky work; can be built on synthetic rings).
- Planetary capture advice, first version proposes only: [#680](https://github.com/skyctl-space/skyctl/issues/680) (no pull request yet).
- The stack comparison with PlanetFlow: [#766](https://github.com/skyctl-space/skyctl/issues/766) (waiting for the contributor's rerun with multi-point alignment on).
- The plate-solve and polar items still open after #758 and #759: [#613](https://github.com/skyctl-space/skyctl/issues/613)'s third item (the dense cluster that did not solve), [#541](https://github.com/skyctl-space/skyctl/issues/541) (show the Dec drift and advise on polar alignment), [#723](https://github.com/skyctl-space/skyctl/issues/723) (three-point polar alignment; open, the first panel is #759). One point of the Moon night was not turned into an issue: a one-point pointing offset cannot fix an error that changes across the sky (30.4 arcmin off on Saturn); polar alignment comes first.
- The Moon night's fix list items already done and merged (SIGTERM, the exposure re-send, the auto-stretch, the plate-solve message, the api_shapes flake) are in section 1; the guider priority and the Aggressiveness slider are merged too.
- Mount limits editor: [#711](https://github.com/skyctl-space/skyctl/issues/711) (open); Park and Send home separation: [#718](https://github.com/skyctl-space/skyctl/issues/718) (open, built in #744, left open for the real-mount check).

## 3. Gates for the release

All of these before the tag:

1. [#775](https://github.com/skyctl-space/skyctl/pull/775), [#778](https://github.com/skyctl-space/skyctl/pull/778), [#779](https://github.com/skyctl-space/skyctl/pull/779), [#780](https://github.com/skyctl-space/skyctl/pull/780) and [#781](https://github.com/skyctl-space/skyctl/pull/781) merged (nothing else open that belongs to the release).
2. Main CI green on the release commit itself (the job `CI passed`), not on an earlier one.
3. That means: `cargo test --workspace`, the smoke test, the four Playwright shards, the arm64 and amd64 package builds and the install containers (Debian 12, Ubuntu 22.04, Ubuntu 24.04), the openapi and api-shapes goldens, and the i18n check. Run the same locally before pushing a fix (`scripts/local-playwright.sh` for the browser tests).
4. The hardware-checklist rows exist for what is new (confirmed: the arrow keys, the service account, park, polar alignment, the guider priority, the Wave speed field in #775, and in #779 and #780 by their file lists; others not checked, see section 1).
5. The Cargo version is bumped to 0.29.1 on the release commit.

## 4. Release steps

From [development.md](development.md#releasing) and AGENTS.md; nothing here is done yet.

1. Make the release commit on a detached worktree from `origin/main` (a version bump of `version` under `[workspace.package]` in `Cargo.toml`), not on a working branch. Push it only as part of the tag.
2. Annotated tag `v0.29.1` on that commit; push **only the tag**. `release.yml` checks that the tag equals the Cargo version, builds the arm64 and amd64 packages and publishes one `SHA256SUMS`.
3. The release notes **open with what changed for Sky-Watcher Wave users**: Home, Go to and Flip send the speed field 0 again, the Go to top speed setting is off, and **0.29.0 should not be used for Home, Go to or Park on a Sky-Watcher Wave** (then the arrow keys in the Files viewer, then the rest). After publishing, edit the warning on the 0.29.0 release to point to 0.29.1.
4. The owner approves publishing and the install on the Pi. Never install on the Pi without telling the owner.

## 5. A local build for deployment

The owner's rule: once all pending work is merged, make a local build for deployment (for a possible sunny-day test). This is not a release and it comes before or instead of the tag if the sun is out first.

- `scripts/pi-deploy.sh user@host` builds the package from the checkout (version `X.Y.Z+dev...`, shown as `(local <commit>)` in the status bar) and installs it. It refuses while the Pi is recording (do not use `--force` during a recording).
- Build from a clean checkout of the merged main, not from a branch with extra work. Say which commit it is.
- Never install on the Pi without telling the owner first; the install restarts the service (tracking, calibration and guiding start again by hand).
- After the install: switch the **session log** on again (a restart switches it off), and check the version at the right of the status bar.

## 6. The first sunny-day test (the Pi, the AM3 and an H-alpha scope)

Use [session-sun.md](session-sun.md) (its sections 1 to 7, the numbers there stay as they are) and [hardware-checklist.md](hardware-checklist.md) (its rows are unnumbered except the seam and sky sections 1 to 17; nothing is renumbered). In this order. **New and unverified in this build** is marked.

1. Before: the status bar shows the build you mean to test, the session log is on, 30 GB free, camera and drive on separate blue USB ports (session-sun, Before you start).
2. **Arrow keys (new, unverified; #767, #769).** With the mount connected, supervised and a hand on the power switch: arrow keys on every tab and in the Files viewer with the pad closed must move nothing; with the pad open and visible they move the mount while held and stop on release, on blur and on a hidden page (hardware checklist, Controls on the picture).
3. **Go to Sun and the offset** (session-sun section 1, gate #280).
4. **Guider priority (new, unverified on the Sun; #747).** Guiding on, a recording of several bursts: the guide error while a burst flushes and is stacked (seam and sky section 16: look at the `engine` and `camera` threads' priority, late-frame count, error before and during).
5. **The meridian flip** (session-sun section 3, gate #280), with the flip message fixed in #778 (no "about 0 min" with no mount).
6. **DATE-OBS against the logs (new, unverified; #780).** Take a short recording; compare the first frame's DATE-OBS (FITS or SER) with the session log's start time of that exposure; it must be the start of the exposure, not the end.
7. **Polar alignment (new, unverified; #759, hardware-checklist seam and sky section 17, and session-sun section 7).** By day there are no stars: do the declination drift measure of session-sun section 7; the plate-solve polar alignment waits for a clear night.
8. **Auto-stretch kept over a restart (new, unverified; #756).** Set the stretch, restart the service, check it is kept; note what else a restart still forgets (#771).
9. **The remote name message (new, unverified; #734, #779).** With Tailscale, check the HTTPS-off message names the published host name and the ways to change it.
10. **The end of the session** (session-sun section 6, gate #155): cooler off when done, the power-off countdown, last.
11. **On a Sky-Watcher Wave only if the owner or the contributor has it at hand:** Home and Go to must send nothing but the target (compare `/api/debug/mount` with the expected `:X104000000000000000000000000` style strings in the #775 test), the tube clear of the pier, the hand on the power switch. This stays "simulators and mock only" until someone does it.
12. After: copy the logs off the Pi and run the `session-debrief` skill.

The H-alpha scope matters for the Sun items only; the Wave item needs a Sky-Watcher Wave mount.

## 7. Dropped balls

Things promised in chat or in issues that have no pull request yet, or that wait on someone. Checked 2026-12-18.

| What | State | Owner of the next step |
|---|---|---|
| The Sky-Watcher support email about the Go to speed field | drafted, **not sent** (the draft is not in the repository: not checked where it is) | the owner sends it |
| The restart memory | [#771](https://github.com/skyctl-space/skyctl/issues/771) created; no pull request | the owner picks the release |
| The proposed issues of the Moon night | ten were proposed ([issues-proposed-2026-12-17.md](issues-proposed-2026-12-17.md)); four are created (#771 to #774); #1, #2, #6 and #9 are fixed by merged pull requests; the idea of showing the angle between the guide axes (proposal 8) and the one-point offset guidance (proposal 10) were not turned into issues | the owner |
| The Haiku review findings | all seven are fixed in [#778](https://github.com/skyctl-space/skyctl/pull/778), open | wait for CI |
| [#513](https://github.com/skyctl-space/skyctl/issues/513) (delete a day folder) | [#781](https://github.com/skyctl-space/skyctl/pull/781) open; whether an agent is still working on it is not checked | wait for CI |
| [#680](https://github.com/skyctl-space/skyctl/issues/680) (planetary capture advice, proposes only) | no pull request, no branch found; whether an agent is on it is not checked | the owner or the coordinator starts it |
| [#562](https://github.com/skyctl-space/skyctl/issues/562), [#601](https://github.com/skyctl-space/skyctl/issues/601) | answered to the contributor; backlog | none |
| The big Moon picture change in skyview | merged as skyview #60 on 2026-12-18 (no open pull request there); the owner's review of it is not recorded | the owner |
| The landing page | skyctl-space.github.io pull request #2 (the sky map section with the live demo), open, waiting for the owner's review | the owner |
| The other open issues | not yet walked through with the owner (the non-contributor issues, such as #711, #718, #723, #541, #585) | the owner and the coordinator |
| [#766](https://github.com/skyctl-space/skyctl/issues/766) | reopened; waits for the contributor | the contributor |
| The three real-hardware 1.0 gates ([#280](https://github.com/skyctl-space/skyctl/issues/280), [#155](https://github.com/skyctl-space/skyctl/issues/155), [#129](https://github.com/skyctl-space/skyctl/issues/129)) | open; need a clear day (flip, power-off with the cooler on, a clean Moon session) | the owner |
| Board entries | the board now matches GitHub for the items from 2026-12-17 on; about 320 older items are still not on it | not scheduled |

## 8. For the owner to decide

- Whether 0.29.1 waits for [#780](https://github.com/skyctl-space/skyctl/pull/780) and [#781](https://github.com/skyctl-space/skyctl/pull/781), or goes with #775 alone as a hot fix and they go to 0.29.2. This plan assumes all five.
- The order of the sky map list in section 2.
- The release notes' wording about 0.29.0.
