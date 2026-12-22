# EAA: a live stack for outreach

**Status: designed, accepted by the owner on 2026-12-21; S1 (the stacker library) and, observing now with no plan, S2 (the server routes, `/api/live-stack*`) and the panel and Live view of S3 are built on the simulators; the run kind with Go to, `#show`, the Observer role and the facts are not.** The full proposal, with its estimates, option table and the Monitor naming study, was written on 2026-12-21 and is kept locally with its mockups, as the other deep-sky mockups are: `docs/project/deep-sky-eaa-and-monitor-name-2026-12-21.md` and `docs/project/mockups-deepsky-eaa-2026-12-21/` (E1 laptop, E2 guest display, E3 start, E4 iPad, E5 phone, E6 the name). They are not committed. This file is what to build.

## What the owner decided (2026-12-21)

The owner accepted the eight recommended answers:

1. **Name**: keep **Monitor** (not Preview). If a friendlier word is ever wanted, the fallback is **Live**, a text-only change (the id `monitor`, the route and the test ids stay).
2. **Where it lives (option A)**: a *Stack / Last frame* mode in Monitor's Live view, a new right-column panel `ds.live_stack` with the controls, and a separate read-only guest page `#show`. Not an eighth workspace, not a third mode, not a profile.
3. **Raw frames** are saved by default (FITS, as in any Still sequence). A **Live only** switch (frames deleted once stacked, off by default) needs **its own ADR** as the second exception to "raw data is the product" (the first is ADR 0033's calibration masters).
4. **Guests**: the **Observer role and revocable show links** (the role ADR 0065 deferred) come before `#show` goes to other devices. Until then `#show` is only "this device, full screen".
5. **Facts**: a curated, translated **showpieces** file of about 150 objects, Messier first, with distance and one sentence each; its sources are approved before anything is copied.
6. **Restarts**: the stack restarts by itself on a new target and after a meridian flip, with a chip; frames that do not align are left out and counted, and after 5 in a row the chip offers *Reset stack*.
7. **Default frame length** for outreach: 10 s, one slider in the start confirmation.
8. **Release**: later, after stage 4 (star detection and HFR on real stars) and the Observer role. S1, which touches only `crates/stack`, starts now.

## What it is

* **A live stack is a run** (a new plan-executor kind, `live_stack`, outside `engine*`): Go to through the server (ADR 0070), centre, then frames of N s until stopped, with the rescue set (Stop motion, Pause) and the run's end and flip handling. The start is one in-place confirmation, like *Go there now*; in daylight it is greyed with its reason, never hidden, and the API decides.
* **The stack is a display product.** Raw data stays the product. *Snapshot* saves the stacked picture (PNG, and a float FITS whose header says it is a live stack) under `stacks/<day>/`; *Reset stack* starts again (Undo 10 s) and never deletes a raw frame.
* **Stacking happens in `skyctl-stack`** (a new `live` command, the separate low-priority process): calibrates each finished frame, detects and matches stars (similarity transform: translation and rotation), adds it to a running weighted mean, rejects frames that would spoil the stack (stars halved, HFR doubled, alignment failed) and counts them, writes `live/stack.fits`, a stretched JPEG and `live-status.json`. The server relays them.
* **Display processing is simple**: a plane fit for the background, an automatic asinh stretch, colour balanced on the background (display only, ADR 0041). No drizzle, no deconvolution. LRGB through a wheel is later.
* **Promise only** "a new picture after every frame, for frames of 2 s or longer" until slice S8 has measured it on a Pi 5 with a real colour camera (the speed figures in the proposal are estimates, not measurements).
* **Guest page `#show`**: the stack, the name, the facts, the count and "one picture vs all together"; no controls. It is really read-only only with an Observer show link (a revocable token that may call only the show routes and sees a status without site or serial numbers; the QR code holds the secret in the fragment, as pairing does).
* **Engine**: v1 needs no change in `crates/server/src/engine*`. A frame tap that never writes to the drive, and the end at dawn or altitude, wait for the engine lane.

## Slices

| # | What | Side | Depends on |
|---|---|---|---|
| S0 | ADR: the live stack (display product, the Live only exception, where it lives); amend ADR 0065 for the Observer role and show links | docs | answers (given) |
| S1 | `skyctl-stack live`: shared star detection (a pure move of `starhfr`/`starfind` into a crate both use), triangle matching, running weighted mean, rejection, colour planes, calibration, background, stretch, JPEG and status; tests on synthetic star fields | `crates/stack` | S0 | 
| S2 | Server: the run kind, the routes (`/api/live-stack`, its picture, display, reset, snapshot), goldens and OpenAPI | server | S1's file contract |
| S3 | Web: `ds.live_stack`, the Live view's *Stack / Last frame*, count chips, *Names in the field*, an Outreach layout preset, en/es/fr, a tour step, e2e on the simulated star field | web | S2 (a fixture first) |
| S4 | Web: *Live stack…* on the map's Target tab and the Target form, *Showpieces tonight* chips | web | S2, ADR 0084 S2 |
| S5 | The guest page `#show` | web | S2 |
| S6 | The Observer role and show links | server + web | S0 |
| S7 | The showpieces file and its translations; labels in the field from the solve | content + web | sources approved |
| S8 | Measure on the Pi 5 with a real colour camera; set the promise in the guide (`hardware-verification`) | hardware | S1, S2 |

S1 is running (2026-12-21); S2 onwards start after the lanes of [plan-1.0.md](../plan-1.0.md) drain (lane L12). Order of work: after stage 4 in [plan.md](plan.md).

## Panels

`ds.live_stack` has a "not started" row in [panels.md](panels.md) (`web/scripts/check-deepsky-panels.mjs` accepts it while nothing is registered); the row changes when slice S3 registers the panel. The `#show` page gets its line under "Screens and settings that are not panels" in the pull request of S5.
