# 0079. The unattended flip aims with a learned jump, waits for the target, and resumes the recording

- Status: Accepted (the owner's decisions of 2026-12-18, after the first real automatic Sun flip on a ZWO AM3)
- Date: 2026-12-18

## Context

The first real automatic flip worked in the end but took ten minutes and ended with the owner's hands on it: the search aimed at the pre-flip coordinates (the jump between pier sides is about 0.6 degrees in RA and 1.3 in Dec), each look took about 40 seconds, centring by guide pulses took minutes, the tracker's loss was called "the picture went dark" while only a limb arc showed, the flip gave up as "the Sun is not in view" while the tracker was still flickering, and neither guiding nor the recording came back (the files restarted at b001). The flip pill then stayed on the screen for half an hour. This adds to [ADR 0047](0047-learn-the-mounts-pointing-offset-per-pier-side.md) (it keeps its offsets and search).

## Decision

1. **A flip jump is stored per mount model and site** (`flipjump.rs`, config key `flip_jumps`, site rounded to 0.1 degree): the second side's offset minus the first's, learned automatically once the Sun has been steady at its framing for 5 s after a turned-over flip (event `flip_jump_learned`, smoothed 0.5 with the old value when within 1 degree, refused beyond 3). It is used as the aim of the next flip ONLY when no offset of the new side is known (event `flip_jump_used`); never invented. `status.mount.flip_jump` shows it, `DELETE /api/mount/flip-jump` forgets it.
2. **The flip never waits for sun or cloud, and the search starts at once, also in a dark picture** (the owner, 2026-12-18: an empty frame is more likely a pointing error than cloud). Cloud patience (15 minutes, `Keep waiting`) applies only after a search has failed.
3. **Searching is limited to the flip's side of the meridian** (30 s of hour angle margin): a look across it makes the mount counter-flip, which is what took 40 s a look (2 to 9 s on the right side in the mount log).
4. **Centring waits 90 s for a flickering tracker** before giving up, and a loss whose centre is outside the frame with only a limb arc visible says so (`tracking.lost_arc_only`); the darkness test scales the expected light by the disc's coverage of the frame.
5. **Centring is by a Go to first** (a nudge from the calibration: at most 3, each at most 0.6 degree, only above 150 px, stopped when an error does not shrink to 0.8 of the last), then by guiding. The framing is reached when the error is within 30 px for 4 s.
6. **If it is not reached in 6 minutes the flip asks** (`status.flip_ask`, `PUT /api/mount/flip/answer` `resume` or `recentre`) and after 60 s goes on by itself at the best framing with a warning notice.

6a. **The flip needs you** (`status.flip_help`, answers by `PUT /api/mount/flip/answer`): a search that ends without the target (`search_failed`, `cloud_wait` when the picture stayed dark), a search the person paused (`pause_search`, any time while it looks: `paused_by_user`), a mount that did not turn over (`not_turned_over`, with `deadline_unix`, about 19 minutes past the meridian) or stopped answering (`link_lost`). The recording stays paused, guiding is off, the framing is kept. Answers: `resume` (the person framed it: back to centring, guiding and the recording follow), `search_again`, `keep_waiting` (looks again with the cloud patience as the limit), `flip_again` (not turned over), `abort` (every move stops, the automatic flip does not start again for this crossing; body `recording`: `leave_paused` or `end`). Abort is also possible before (armed) and during the flip (`status.flip_abortable`).
7. **A flip that does not finish pauses the recording** with the same pause as the person's (same names, numbering goes on, the gap is named), instead of dropping it. A finished flip resumes guiding and the recording by itself; the flip says done only then.
8. The flip pill clears itself once guiding holds and the recording runs, has its own close button and goes after two minutes unless it needs the person.

## Consequences

Simulator only so far: the nudge's signs and scale on a real AM3, the side margin, the jump values and the cause of the 40 s looks (read from the mount log) are on the hardware checklist (section 20). The needs-you prompt and the pill are drawn minimally; the redesigned UI draws them from the status fields.

## Addendum, 2026-12-22: the nudge is off on a ZWO mount, and a far target is centred by long moves

The first flip with the Sun-radius fix (ZWO AM3, the Sun larger than the frame): the search found the Sun at look 11 (1.56 degrees in Dec), 622 px from its framing. The nudge (point 5) went 0.137 degrees SOUTH and the Sun moved 595 px further away (622 to 1218 px, the other side of the framing): on the west side the AM3's `:Mgn#` moves the pointing north, the opposite of what `pointing::effective_signs` assumes for a mount whose Dec guide command follows the pier. Guiding then took the 1217 px back at 2.3 px/s (Dec at 0.5x in 1.5 s pulses, a judgement every 5.6 s), the flip asked after 6 minutes and went on 476 px off; normal guiding took 113 to 82 px in 3 min 23 s (one correction per half window), and the owner framed the rest by hand.

1. **The nudge is skipped on a mount whose Dec guide command follows the pier** (the owner's decision, 2026-12-22): event `flip_nudge_skipped` with the keyed text `flip.nudge_skipped_dec_sign_unverified`. `effective_signs` is not changed; Sync off the axis and the pointing offsets still use it (hardware checklist, section 20).
2. **A nudge acts only on a steady position**: the target held within 25 px of its mean for 2 s (the mean is used), never one measurement; after 10 s without that, guide pulses do it.
3. **Above 300 px the flip's guider centres by long moves** (`Guider::with_centring`, docs/project/tracking-algorithms.md): the fast speed on both axes, a 2 s probe per axis then moves of up to 30 s as holds re-issued every 2.5 s, each judged on a fresh averaged measurement, never past the error less half a dead band, handing over to routine guiding at two dead bands; a move that goes the wrong way stops guiding and ends the flip with `flip.centring_wrong_way`. The flip's centring, re-centring and its hold after a loss use it; routine guiding never does. Simulators only.
4. The jump is learned from the mount's own position against the Sun's ephemeris (not the picture) once the Sun has been within 150 px of its framing for 5 s; on 2026-12-22 that was at 11:51:49, 116 px off (about 0.025 degrees), before the owner's manual framing, so the learned -0.42 / +1.40 degrees was not disturbed by it.

