# Plan to 1.0

The living plan: where the project stands, what is left before 1.0, what is waiting on whom, and what we decided and why. It is kept by hand (the `plan-sync` skill in `.claude/skills/` says how), so nobody has to rebuild it from the board. The board and the issues stay the source of truth for each item; this page is the map. What 1.0 means is written in the [roadmap](roadmap.md#what-1-0-means).

**Last updated:** 2026-12-12 (after the issue-by-issue review and the first round of work from it).

## Snapshot

| | |
|---|---|
| Latest release | **0.22.4** (2026-12-12): the Player One filter wheel (confirmed working on a real wheel on 2026-12-13), the stacker fix, the dim-picture fix for the Sun model, the saved tracking rate, the Record tab phone layout, the Go to card |
| On the owner's Pi | 0.22.3, installed 2026-12-12 (0.22.4 and what follows are not on it yet). Session log must be switched on again after every restart |
| Merged, not released | the mount's pointing offset learned per pier side and added to Go to and the flip, with the "Centre the Sun, then tap here" chip (#394, #280 part 1); every device disconnected the same way (#395); the rarely used rail items under one Tools button on a phone in portrait (#397); ADR 0021 amended for Plate solve (#396). The next release is **0.23** |
| Open pull requests | none |
| Board | Done and Needs hardware are in step with GitHub. Gates are the milestone **1.0**; wanted features carry the label `wanted-for-1.0` |
| Next real events | translations start the week of 2026-12-14; the annular or partial eclipse of 2027-02-06 (the real test of the eclipse support); a total eclipse on 2027-08-02 |

## Gates (milestone 1.0)

All must be closed for 1.0. Each row says the next action and who does it.

| Issue | What | State | Next action |
|---|---|---|---|
| [#96](https://github.com/ddompe/rustflare/issues/96) | The Sun model accepted a false position when the picture went dark | Fixed once; a new variant seen on 2026-12-12: after a dark spell of about 20 s the first dim frames gave a fit about 1700 px outside the frame, accepted for about 12 s. No guide pulse was sent, so the mount did not move | Fix merged (#386): under 15 percent of the good light a measurement can only confirm the model, never re-lock it. Owner: check on the Sun with the dark-spell test ([Sun checklist](session-sun.md)); it closes only after that |
| [#280](https://github.com/ddompe/rustflare/issues/280) | After a meridian flip the Sun lands about 1.7 degrees away (about four frames) | Verified from the logs of a real flip that our numbers are right; the miss is the optics (see *What we measured*) | Design accepted (ADR 0047): learn the offset per side from any centred body, search out to 1.8 degrees, inside the flip. Code next, then a real flip |
| [#155](https://github.com/ddompe/rustflare/issues/155) | The unattended end of a session: mount home, Pi powered off | Never run on the real Pi (the cooler step cannot be tried: the Apollo-M MINI has no cooler) | Owner: the test in the [Sun checklist](session-sun.md), last item of a session |
| [#129](https://github.com/ddompe/rustflare/issues/129) | Guiding on the Moon, with #216 (rate after a reconnect) and #217 (false "picture went dark" on the Moon) | Built and tested on frames offline; no real Moon session since | Owner: one session with the [Moon checklist](session-moon.md) |
| [#283](https://github.com/ddompe/rustflare/issues/283) | Three layout defects on the Record tab on a phone | Fix merged (#389), checked on screenshots at 320, 360, 390 and 412 px on the simulators | Owner: look at it on the phone and close the issue if the three defects are gone |

## Wanted for 1.0 (label `wanted-for-1.0`, may slip to 1.1)

[#81](https://github.com/ddompe/rustflare/issues/81) image turn-over after a flip; [#122](https://github.com/ddompe/rustflare/issues/122) seeing per frame and burst; [#125](https://github.com/ddompe/rustflare/issues/125) scale from a star drift; [#218](https://github.com/ddompe/rustflare/issues/218) Sync from a Moon feature; [#369](https://github.com/ddompe/rustflare/issues/369) colour stacking on a real colour camera; [#90](https://github.com/ddompe/rustflare/issues/90) stacker speed while the camera streams; [#153](https://github.com/ddompe/rustflare/issues/153) EAF temperature log; [#227](https://github.com/ddompe/rustflare/issues/227) ASI533MC frame rate; [#134](https://github.com/ddompe/rustflare/issues/134) Baily's beads; [#144](https://github.com/ddompe/rustflare/issues/144) ephemeris precision; [#368](https://github.com/ddompe/rustflare/issues/368) saved tracking rate for Sky-Watcher and OnStep.

## Not gates

- The eclipse support ([#141](https://github.com/ddompe/rustflare/issues/141)) ships as built and rehearsed on the simulators; the eclipse of 2027-02-06 is its real test.
- Translations ([#335](https://github.com/ddompe/rustflare/issues/335) to #339) are 1.1.
- Plate solving ([#225](https://github.com/ddompe/rustflare/issues/225)): experimental, never solved on a real sky.
- The HAE69C meridian flip and Sync ([#106](https://github.com/ddompe/rustflare/issues/106), [#156](https://github.com/ddompe/rustflare/issues/156)): listed as not verified.
- Real-session screenshots ([#110](https://github.com/ddompe/rustflare/issues/110)).
- Contributor hardware checks ([#365](https://github.com/ddompe/rustflare/issues/365) Gemini flip-flat, [#366](https://github.com/ddompe/rustflare/issues/366) ToupTek, [#367](https://github.com/ddompe/rustflare/issues/367) Sky-Watcher) and the Player One filter wheel ([#341](https://github.com/ddompe/rustflare/issues/341)): wait for the people with the gear.
- Verification issues split out of the 2026-12-08 checklist ([#379](https://github.com/ddompe/rustflare/issues/379) to [#382](https://github.com/ddompe/rustflare/issues/382)): drive unmount, pause and resume cycles of the stacker, Files download of 300 items, flat darks and the guide pause option. They ride along in sessions; they do not block.

## Waiting on people

| Who | What | Where |
|---|---|---|
| Contributor with the ToupTek, Gemini, Sky-Watcher and Player One gear (GitHub phil1789) | Optional checks, no deadline; asked for help on #365 to #369. Answered #224 (done) and #341 (no Player One wheel) | the issues |
| The friend with the x86 mini PC | Update to 0.22.3 and choose the folder on his large partition (More > Storage). We do not know which account his service runs as; the entry and the hint work either way | owner relays |
| Owner | Read the UI guidelines page and the consistency critique (#391) and decide, item by item, which picture-time controls still living in the tabs move to the left rail and its cards | #391 |
| Owner | Look at the Record tab and the Go to card on the phone (#283; then the Aim tab's Go to may become a launcher). Field checks with the session log on: the dark spell (#96), a Go to and a flip with the offset chip (#280), a Moon session (#129), the end-of-session power-off (#155) | the checklists |

## What we measured (keep, it drives the code)

- **The meridian flip, 2026-12-12 (AM3, the Sun).** The app's saved position before the flip, the Go to target after it and the time that passed were all right (the Go to was the saved position to the second; 181 s moves the Sun under one pixel). The same mount coordinates land 1.68 degrees apart on the two sides: Dec +1.62 degrees and RA times cos(dec) -0.47 degrees. That fits an optical axis not square to the Dec axis (about 0.8 degrees in Dec, 0.24 in RA) on top of the polar alignment. The frame is 0.46 degrees wide.
- **The mount's offset from the true Sun, with the Sun centred.** Morning +0.225 degrees RA (times cos dec), -1.109 degrees Dec; before the flip +0.211, -1.085 (stable to about 0.02 degrees over an hour); after the flip, centred by hand, -0.263, +0.533. A Go to Sun sends the ephemeris position as if the mount's coordinates were true, which is why the first Go to of the morning needs a search with the hand controller.
- **The AM3 does not report its pier side.** The `:GAST#` flags are identical on both sides in steady state (a transient `...291` while slewing). The app derives the side from the hour angle and its own flip record, and does not judge a mount at home or parked.
- **Cloud and stacks.** Of 204 bursts on 2026-12-12 (0 dropped frames), 127 had the Sun in the frame and none of those stacks had a patchwork above 1 percent; the patchy ones were under thick cloud (patchwork up to about 10 percent), which the grade flags. Level matching takes about 5 percent down to about 0.4 percent.
- **Binning a colour Player One camera** keeps the mosaic: the four colour phases keep their ratios and the noise falls as 1/N (#224, measured by the contributor).
- **The Sun's fitted radius** runs 0.3 to 0.8 percent above the optics' (1231 against 1228.5 px). Accepted, no action (#101).

## Decisions log

Newest first. One line each: date, what, why.

- 2026-12-13: 0.23 is cut and deployed to the owner's Pi; the next work is #280 part 2 (the search after a flip). The dedicated service account idea is dropped. The session checklists carry the field checks for the pointing offset and its chip.
- 2026-12-13: the Player One filter wheel is confirmed working on a real wheel (#341 closed); the next release is numbered 0.23, not 0.22.5.
- 2026-12-12: Plate solve may be hidden on the Sun profiles; it is the one decided exception to ADR 0021 (a Sun user never has stars). Devices are disconnected the same way (a quiet Disconnect in their own section). On a phone in portrait the rarely used rail items sit under one Tools button.
- 2026-12-12: ADR 0047 accepted: the search after a flip may move the mount by itself, out to 1.8 degrees; any centred body (Sun, Moon, planet) updates the pointing offset, planets weighted lower.
- 2026-12-12: the Aim tab's Go to becomes a launcher for the Go to card once the owner has seen the card on the phone.
- 2026-12-12: the Go to card holds the Go to control itself when idle (the Aim tab unchanged for now); the Aim tab section may become a launcher later once it has been seen on the phone.
- 2026-12-12: a UI consistency critique and a written UI guidelines page are being made by an agent (#391); the left rail with its floating cards (controls used while looking at the picture) is the established design principle and is documented as such, with the places that do not follow it yet listed for decision.
- 2026-12-12: a Player One filter wheel driver is written from the Linux SDK (#390); a release follows its merge so the friend can test it.
- 2026-12-12: 1.0 gates are the bugs and hardware checks; features are `wanted-for-1.0` and may slip to 1.1, so 1.0 is not held for new features.
- 2026-12-12: eclipses are not a 1.0 gate; the first real eclipse (2027-02-06) validates the support after 1.0.
- 2026-12-12: translations are 1.1.
- 2026-12-12: the Sun model and shadow-proof detection (#79) count as verified by the real sessions; a later problem is a new bug.
- 2026-12-12: the right-hand settings rail (#282) is dropped; the app stays with tabs and Hide controls.
- 2026-12-12: the service account stays the installing user; the second-partition storage entry and a hint cover the rest. A dedicated `rustflare` account with a narrow privileged helper was discussed (a hand-mounted root-owned drive and exFAT sticks are the hard cases) and, on 2026-12-13, dropped altogether.
- 2026-12-12: the second-partition storage entry points at a folder in the service account's home; no installer step that creates folders.
- 2026-12-12: closed as verified or by decision, with a note on each issue: #79, #80, #82, #89, #101, #102, #107, #132, #154, #224, #226, #281, #282.

## How to keep this page current

Use the `plan-sync` skill (it refreshes the snapshot and the tables from GitHub and asks before it records a decision) and, after a field session, the `session-debrief` skill (it reads the logs, ticks the checklist, comments on the issues and then runs `plan-sync`). Both are local skills in `.claude/skills/` on the owner's machine (that folder is not committed, like `pi-hotpatch`); their text is short, so a copy can be rebuilt from this page's description if the folder is lost.

Rules for this page: dates are absolute; a decision is written down only when the owner has made it; nothing personal goes in (no serial numbers, coordinates, account names or addresses); numbers come with where they were measured.
