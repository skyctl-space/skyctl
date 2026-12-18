# 0079. The unattended flip aims with a learned jump, waits for the target, and resumes the recording

- Status: Accepted (the owner's decisions of 2026-12-18, after the first real automatic Sun flip on a ZWO AM3)
- Date: 2026-12-18

## Context

The first real automatic flip worked in the end but took ten minutes and ended with the owner's hands on it: the search aimed at the pre-flip coordinates (the jump between pier sides is about 0.6 degrees in RA and 1.3 in Dec), each look took about 40 seconds, centring by guide pulses took minutes, the tracker's loss was called "the picture went dark" while only a limb arc showed, the flip gave up as "the Sun is not in view" while the tracker was still flickering, and neither guiding nor the recording came back (the files restarted at b001). The flip pill then stayed on the screen for half an hour. This adds to [ADR 0047](0047-learn-the-mounts-pointing-offset-per-pier-side.md) (it keeps its offsets and search).

## Decision

1. **A flip jump is stored per mount model and site** (`flipjump.rs`, config key `flip_jumps`, site rounded to 0.1 degree): the second side's offset minus the first's, learned automatically once the Sun has been steady at its framing for 5 s after a turned-over flip (event `flip_jump_learned`, smoothed 0.5 with the old value when within 1 degree, refused beyond 3). It is used as the aim of the next flip ONLY when no offset of the new side is known (event `flip_jump_used`); never invented. `status.mount.flip_jump` shows it, `DELETE /api/mount/flip-jump` forgets it.
2. **The flip never waits for sun or cloud.** It goes on the clock. If the picture was dark when it began (cloud), the search does not run (looks would move the mount for nothing): it waits up to the patience (15 minutes, checked every second), then stops waiting and says so.
3. **Searching is limited to the flip's side of the meridian** (30 s of hour angle margin): a look across it makes the mount counter-flip, which is what took 40 s a look (2 to 9 s on the right side in the mount log).
4. **Centring waits 90 s for a flickering tracker** before giving up, and a loss whose centre is outside the frame with only a limb arc visible says so (`tracking.lost_arc_only`); the darkness test scales the expected light by the disc's coverage of the frame.
5. **Centring is by a Go to first** (a nudge from the calibration: at most 3, each at most 0.6 degree, only above 150 px, stopped when an error does not shrink to 0.8 of the last), then by guiding. The framing is reached when the error is within 30 px for 4 s.
6. **If it is not reached in 6 minutes the flip asks** (`status.flip_ask`, `PUT /api/mount/flip/answer` `resume` or `recentre`) and after 60 s goes on by itself at the best framing with a warning notice.
7. **A flip that does not finish pauses the recording** with the same pause as the person's (same names, numbering goes on, the gap is named), instead of dropping it. A finished flip resumes guiding and the recording by itself; the flip says done only then.
8. The flip pill clears itself once guiding holds and the recording runs, has its own close button and goes after two minutes unless it needs the person.

## Consequences

Simulator only so far: the nudge's signs and scale on a real AM3, the side margin, the jump values and the cause of the 40 s looks (read from the mount log) are on the hardware checklist (section 20). The needs-you prompt and the pill are drawn minimally; the redesigned UI draws them from the status fields.
