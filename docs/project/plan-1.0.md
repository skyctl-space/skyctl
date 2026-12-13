# Plan to 1.0

The living plan: where the project stands, what is left before 1.0, what is waiting on whom, and what we decided and why. It is kept by hand (the `plan-sync` skill in `.claude/skills/` says how), so nobody has to rebuild it from the board. The board and the issues stay the source of truth for each item; this page is the map. What 1.0 means is written in the [roadmap](roadmap.md#what-1-0-means).

**Last updated:** 2026-12-13, evening (after the first real flip with the new code and the first full day of the guiding diagnostics).

## Snapshot

| | |
|---|---|
| Latest release | **0.23.0** (2026-12-13): the mount's pointing offset learned per pier side and added to Go to and the flip, with the "Centre the Sun, then tap here" chip (#280 part 1); every device disconnected the same way; the Tools button on a phone in portrait; Plate solve may be hidden on the Sun profiles. 0.22.4 (2026-12-12) had the Player One filter wheel (confirmed on a real wheel 2026-12-13), the stacker fix, the dim-picture fix, the saved tracking rate and the Go to card |
| On the owner's Pi | `0.23.0 (local b209e03)`: 0.23.0 plus the guiding diagnostics, installed mid-session on 2026-12-13. It has the flip search and the pointing offset, but not the side fix (#408), the AM3 Dec fix (#411), the flicker tags or the timeline. The guide speed was raised from 0.2 to 0.5 on the owner's request. The mount is at home and the Pi is idle. Session log must be switched on again after every restart |
| Merged, not released | The next release is **0.24.0**: the search for the Sun inside a flip when it is not in view (#403), the calibration restore that judges the side the mount was sent to (#404), the guiding diagnostics and their flicker tags (#405, #406), a flip with an off-centre region of interest (#407), the pointing side after a flip sent near the meridian and the centre chip as the last resort (#408), the stacking modes no longer greyed for a colour camera (#399, contributor), turning recordings over after a flip (#400, contributor), the flip milestone timeline (#410) and only the right ascension direction turned over for the AM3's calibration (#411) |
| Open pull requests | #409 (the pointing offset from an off-centre object): to be adjusted for the AM3's Dec direction on the west side, then merged |
| Board | Done and Needs hardware are in step with GitHub. Gates are the milestone **1.0**; wanted features carry the label `wanted-for-1.0` |
| Next real events | translations start the week of 2026-12-14; the annular or partial eclipse of 2027-02-06 (the real test of the eclipse support); a total eclipse on 2027-08-02 |

## Gates (milestone 1.0)

All must be closed for 1.0. Each row says the next action and who does it.

| Issue | What | State | Next action |
|---|---|---|---|
| [#280](https://github.com/ddompe/rustflare/issues/280) | After a meridian flip the Sun lands about 1.7 degrees away (about four frames) | First real flip with the new code, 2026-12-13: it aimed with the carried position (no west offset was known yet), thick cloud made the picture black so the search did not run (a dark picture ends it), the owner re-framed by hand; the app's turned-over calibration was wrong for the AM3's Dec axis (fixed, #411) and no offset could be learned after a flip sent at +1 minute (fixed, #408). The west offset, estimated from the logs, is about (-0.03, +0.43) degrees | Owner: one more flip with a build that has #403 to #411 in clear light, to see the search find the Sun, the west offset learned by itself and guiding hold across the flip. Gate closes when a flip lands the Sun inside the frame or the search finds it |
| [#155](https://github.com/ddompe/rustflare/issues/155) | The unattended end of a session: mount home, Pi powered off | Half run on 2026-12-13: a 3-burst recording with *send the mount home when finished* ended, the guider stopped itself, the stacker finished and the mount went home; the Pi stayed on on purpose. The countdown and the power-off itself have not run (the cooler step cannot be tried: the Apollo-M MINI has no cooler) | Owner: the full test in the [Sun checklist](session-sun.md), last item of a session |
| [#129](https://github.com/ddompe/rustflare/issues/129) | Guiding on the Moon, with #216 (rate after a reconnect) and #217 (false "picture went dark" on the Moon) | Built and tested on frames offline; no real Moon session since | Owner: one session with the [Moon checklist](session-moon.md) |
| [#283](https://github.com/ddompe/rustflare/issues/283) | Three layout defects on the Record tab on a phone | Fix merged (#389), checked on screenshots at 320, 360, 390 and 412 px on the simulators | Owner: look at it on the phone and close the issue if the three defects are gone |

## What we can work on now (no hardware needed)

In the order I would take it. Each is a pull request; nothing here needs the Pi.

1. **#409, the off-centre offset save**: the AM3's Dec command reverses with the pier side, so on the west side the Dec sign of the correction is the opposite one; rebase on #411 and use `dec_guide_follows_pier`, with a test from the 2026-12-13 numbers. Then the chip and the flip messages say 'frame it as you want it' instead of 'centre it'.
2. **A quality gate on a calibration**: refuse (or flag) one whose residual is above about a quarter of the distance it moved, and warn when it is made with only a small arc of limb in view (both calibrations made under cloud on 2026-12-13 had residuals of about 20 px and were accepted).
3. **The guider raises its own pulse capacity** when the learned drift is more than a pulse can deliver, instead of stopping on divergence (a 1 px/s drift against 2.5 px pulses).
4. **The framing marker** on the picture after a flip that failed (the remembered framing, mirrored), the follow-up of #410.
5. **Small wording and log fixes**: the `mount_moving_not_ours` note after our own go-home, the flip messages 'centre it by hand' to 'put it back in its framing'.
6. **The Aim tab's Go to as a launcher** for the Go to card.
7. **Cut 0.24.0** once 1 to 3 are merged or the owner prefers to cut now; then deploy when the Pi is idle (the Pi is on a local build).
8. **Wanted for 1.0 that is pure code**: #122 seeing per frame and burst, #125 scale from a star drift, #218 Sync from a Moon feature, #368 the saved rate for Sky-Watcher and OnStep (the OnStep half needs a unit), #144 and #134 for the eclipses.

## Wanted for 1.0 (label `wanted-for-1.0`, may slip to 1.1)

[#122](https://github.com/ddompe/rustflare/issues/122) seeing per frame and burst; [#125](https://github.com/ddompe/rustflare/issues/125) scale from a star drift; [#218](https://github.com/ddompe/rustflare/issues/218) Sync from a Moon feature; [#90](https://github.com/ddompe/rustflare/issues/90) stacker speed while the camera streams; [#153](https://github.com/ddompe/rustflare/issues/153) EAF temperature log; [#227](https://github.com/ddompe/rustflare/issues/227) ASI533MC frame rate; [#134](https://github.com/ddompe/rustflare/issues/134) Baily's beads; [#144](https://github.com/ddompe/rustflare/issues/144) ephemeris precision; [#368](https://github.com/ddompe/rustflare/issues/368) saved tracking rate for Sky-Watcher and OnStep. Done and closed: #81 (recordings turned over after a flip: merged, not yet run through a real flip; its hardware row stays in the [hardware checklist](hardware-checklist.md)) and #369 (colour stacking, clean on real ASI533MC data).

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
| The friend with the x86 mini PC | Update (apt) and choose the folder on his large partition (More > Storage). We do not know which account his service runs as; the entry and the hint work either way | owner relays |
| The contributor who sent #399 and #400 | Both merged; asked to report the first real flip with the turn-over option on, on its hardware-checklist row | #400 |
| Owner | Read the UI guidelines page and the consistency critique (#391) and decide, item by item, which picture-time controls still living in the tabs move to the left rail and its cards | #391 |
| Owner | Look at the Record tab (#283) and the Go to card on the phone; then the Aim tab's Go to becomes a launcher. Field checks with the session log on, from the [Sun checklist](session-sun.md): a flip in clear light with the 0.24.0 build, the full end-of-session power-off (#155), a Moon session (#129). A polar alignment check: the Dec drift after the flip was about 1 px/s | the checklists |

## What we measured (keep, it drives the code)

- **The meridian flip, 2026-12-12 (AM3, the Sun).** The app's saved position before the flip, the Go to target after it and the time that passed were all right (the Go to was the saved position to the second; 181 s moves the Sun under one pixel). The same mount coordinates land 1.68 degrees apart on the two sides: Dec +1.62 degrees and RA times cos(dec) -0.47 degrees. That fits an optical axis not square to the Dec axis (about 0.8 degrees in Dec, 0.24 in RA) on top of the polar alignment. The frame is 0.46 degrees wide.
- **The mount's offset from the true Sun, with the Sun centred.** Morning +0.225 degrees RA (times cos dec), -1.109 degrees Dec; before the flip +0.211, -1.085 (stable to about 0.02 degrees over an hour); after the flip, centred by hand, -0.263, +0.533. A Go to Sun sends the ephemeris position as if the mount's coordinates were true, which is why the first Go to of the morning needs a search with the hand controller.
- **The AM3 does not report its pier side.** The `:GAST#` flags are identical on both sides in steady state (a transient `...291` while slewing). The app derives the side from the hour angle and its own flip record, and does not judge a mount at home or parked.
- **The first real flip with the new code, 2026-12-13 (AM3, the Sun, partial limb).** Offset learned this morning on the first side: +0.483 degrees RA (times cos dec), -0.958 Dec (about 0.26 degrees off 12-12's RA, same size in Dec). The automatic flip started 1 minute after the meridian and the slew took 39 s; the picture was black under cloud, so the flip ended after 20 s with the Sun not in view (a dark picture ends it; the search did not run). The mount was then 3 minutes past the meridian. With the Sun framed off-centre by the owner (about 380 px right of and 730 px below the centre), the raw mount minus Sun is (-0.209, +0.397) degrees; corrected for the Sun's distance from the axis with the new calibration it is (-0.03, +0.43), against (+0.01, +0.66) predicted from this morning's value plus the 12-12 flip jump (-0.47, +1.62): the sign convention of #409 is supported on RA, Dec is 0.23 degrees short (one measurement of a partial-limb fit).
- **The AM3's guide axes across a flip.** Calibrations on 12-12 before and after the flip: right ascension direction turned by about 154 degrees, declination by about 7. On 2026-12-13 the app's turned-over calibration (both reversed) made every declination correction push the Sun the wrong way (declination gain -0.83 against +1.20 for right ascension, six corrections, then eight negative responses and a divergence stop); a calibration made on the new side agreed (right ascension reversed, declination the same). The declination command follows the pier (PHD2's "reverse Dec output after meridian flip"): only the right ascension direction is turned over for the AM3 (#411).
- **Guiding gains, 2026-12-13.** Of 35 usable responses on the first side, the picture moved 0.73 times what the calibration predicted (median; middle half 0.36 to 1.05), 0.93 for corrections of at least 5 px and 0.48 for smaller ones (noise); direction within 45 degrees for 27 of 35. The guider held 6 to 12 px for 30 minutes through light cloud with the tracker flickering 20 times. A cloud-made calibration is poor (residual 19.5 to 21 px, the declination rate 8.7 px/s against 14.8 in clear light).
- **Declination drift after the flip.** Near and past the meridian the Sun drifted about 1 px/s (0.8 arcsec per second) along the declination axis and a 1.5 s pulse at 0.2 times sidereal moved it only 2.5 px, so the guider lost it and stopped; the polar alignment is suspected (about 1 degree: the morning offsets). The guide speed was raised to 0.5.
- **Dark spells (the #96 check), 2026-12-13.** 161 dark spells and 160 finds in about nine hours; none of the finds was more than 600 px outside the frame, the model's estimate and the measurement never differed by more than about 46 px, no dead reckoning gave up.
- **The stacker while streaming (#90).** 410 jobs, about 10 s per 100-frame burst (two to three cores busy); a controlled idle-against-streaming comparison of the same burst was not done.
- **A colour stack on real data.** Two Saturn bursts of the ASI533MC (2026-12-07, 500 frames each, binned 2x) stacked offline as three planes: colour, no checkerboard (0.0006 percent of the energy at the Nyquist frequency), no fringes on the ring edges.
- **Cloud and stacks.** Of 204 bursts on 2026-12-12 (0 dropped frames), 127 had the Sun in the frame and none of those stacks had a patchwork above 1 percent; the patchy ones were under thick cloud (patchwork up to about 10 percent), which the grade flags. Level matching takes about 5 percent down to about 0.4 percent.
- **Binning a colour Player One camera** keeps the mosaic: the four colour phases keep their ratios and the noise falls as 1/N (#224, measured by the contributor).
- **The Sun's fitted radius** runs 0.3 to 0.8 percent above the optics' (1231 against 1228.5 px). Accepted, no action (#101).

## Decisions log

Newest first. One line each: date, what, why.

- 2026-12-13: #96 and #369 closed by the owner (the Sun model: 161 natural dark spells with no false position; colour stacking: clean on real data). #81 stays closed; the next release is 0.24.0.
- 2026-12-13: the meridian flip gets a milestone timeline: a slim strip over the picture that opens into a list, with the search drawn inside it and a web search link (merged, #410). After a flip the user re-frames the object as it was framed before the flip (mirrored, because the picture turned), not centres it; the wording follows, and the 'Centre the Sun, then tap here' chip is the last resort. The owner at the mount approved: the framing offset from the centre stays the same size and flips sign.
- 2026-12-13: turning recordings over after a flip is accepted as a raw-frame exception (#400, off by default, flagged in the notes), with a warning about the cost on every frame.
- 2026-12-13: the guide speed on the owner's Pi was raised from 0.2 to 0.5 because the Dec drift after the flip outran the corrections.
- 2026-12-13: the Aim tab's Go to becomes a launcher for the Go to card after the session (the owner said yes, after the session).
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
