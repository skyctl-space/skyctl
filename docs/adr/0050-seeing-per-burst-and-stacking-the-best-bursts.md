# 0050. The seeing of each burst, a ranking of bursts in Files, and the best N stacked together

- Status: Accepted (synthetic bursts and mocked listings only; not yet run on the Pi or on real recordings)
- Date: 2026-12-13
- Refines: [0036](0036-grade-stacks-against-their-folder.md) (grading stacks), [0041](0041-stack-colour-recordings-as-three-planes.md) (colour stacks are ranked on their luminance)
- Issue: #122

## Scoping: what the stacker and Files already measure, and what issue #122 asks for that was missing

**Already there.**

- *Per frame, inside one burst.* The stacker ranks every frame (`stack::stack_frames`, pass A and the alignment passes): the Laplacian of the aligned frame, projected on the Laplacian of the burst's own aligned mean, per unit of the frame's brightness (`Report.score`, higher is better; colour recordings are ranked on the 2 x 2 means of the mosaic, the luminance, ADR 0041). It keeps the best part (`kept_frames`). The score is returned to the recorder (the `best_frames` mode) but is **not stored** anywhere: not in the manifest, not in a note, not in a header.
- *Per stack.* `Report.signal` (the split-half detail of the stack), the measure of the finished picture (`level`, `sharp`, `noise`, `gradient`, `kept_brightness_rel`; header `STKLEVEL`, `STKSHARP`, `STKNOISE`, `STKGRAD`, `KEPTBRIT`), the patchwork and level matching of multi-point stacks (`STKQUILT`, `STKQRAW`, `STKQIMG`, `STKQBORD`, `STKQGRID`, `STKQBIMG`), `shift_rms_px` (how far the *kept* frames lie from the reference, which includes the mount's drift) and `kept_brightness_rel`, all in `stacks/manifest.json`.
- *Per folder.* The grade of a stack against the other stacks of its folder with the same exposure and gain (`measure::grade_folder`, ADR 0036), the quality 0 to 100, and in Files the sorts by quality, brightness and sharpness, the tags (Dark, Dim, Soft, Noisy, Patchy), *Select the poor stacks* and *Measure* for old stacks (the stacker does it at low priority through `measure-requests/`).

All of that judges a **stack**, after it was made, by its picture. None of it says how good the *seeing* was in a burst, and none of it can be read for a recording that was not stacked.

**Missing, and asked for by #122.**

1. Per-burst seeing numbers kept where Files can read them without opening the SER: the mean of the best 20 to 30 percent of the frames' sharpness scores, the number of good frames, and the wobble of the picture between frames (the centroid jitter). The limb width in arcseconds was marked "later" in the issue and needs the plate scale; it is not built.
2. A ranked list of **bursts** (recordings), not only of stacks, in Files.
3. "Select the best N to stack". The issue and the brief say the stacker's session mode would do it. It does not: `rustflare-stack session` (and the watcher) stack **every recording separately** into its own FITS; nothing in the stacker combines bursts. The combination is new.

**Not done on purpose.** #122 says to score "at record time". Every camera frame goes through the engine thread, which must not take per-frame work, and the stacker already reads every frame to rank it. The numbers are therefore made in the stacker, from what ranking already found, or in a separate pass over a finished SER (the same passes). The recorder and the engine are not touched.

## Decision

1. **One summary per burst, from the ranking the stacker already does** (`crates/stack/src/seeing.rs`, `Report.seeing`). Nothing measures a frame a second time and there is no second sharpness measure. The summary is a small versioned object (`version` 1): `top_mean` (the mean *detail* of the sharpest 25 % of the frames: the number bursts are ranked by), `median`, `good_frames` (frames with at least 80 % of `top_mean`: how steady the good seeing was), `frames`, `top_percent`, `jitter_px` (see 3) and the `exposure_us` and `gain` of the recording.
2. **The detail of a frame is the stacker's own ranking score made comparable between bursts.** The score is relative to the burst's own mean, so two bursts' scores do not compare. The score times one constant of the burst (the length of the mean's Laplacian over the number of valid pixels, which `align_and_score` already computes) is the frame's detail along the burst's common structure per unit of brightness: a dimensionless number, noise cancels (it is not in the common structure). The same code serves mono and colour (the luminance plane, ADR 0041). It is as comparable as the grade of ADR 0036 is: within one folder, one exposure and gain, one optical setup; the server compares a burst only with the bursts of its folder with the same exposure and gain, and only when there are at least three (`rel`: its `top_mean` over their median). Without that it shows the numbers and says "not compared yet".
3. **The wobble is the robust spread of the frame-to-frame change of the alignment shift** (1.4826 times the median absolute deviation of the step, over the square root of two, both axes together, in full-resolution pixels), over *all* the frames in file order, not only the kept ones. A steady drift has a constant step and no spread, so a mount that drifts does not read as bad seeing, and one failed alignment does not move the number. Absent for fewer than 4 frames or without alignment. It is in pixels because the plate scale is not known to the stacker.
4. **Where it is written.** The manifest entry of the stack (`seeing`), the stack's header (`STKSEEV`, `STKSTOP`, `STKSMED`, `STKSGOOD`, `STKSJIT`: the stack carries it when it is copied away) and, for a recording that has no stack, `stacks/seeing.json` (written only by the stacker, through a flushed temporary file). `seeing_of` reads the manifest first, then the file. The header cards of old stacks are not rewritten: a stack made before this change has no summary, and the pass of 5 gives it one in the manifest only.
5. **A pass for recordings stacked before, or never** (`session::seeing_one`, `rustflare-stack seeing <folder | file.ser>...`). It runs the same passes with `Options::rank_only` (read, bin, score, align; no picture) and writes the summary as in 4. In the service it is the request path of ADR 0036: `POST /api/stack/seeing {path}` leaves a file in `seeing-requests/`, the watcher reads it, one recording per turn, only while the recorder is idle and nothing waits to be stacked, ahead of the measuring of old stacks. `GET /api/stack/seeing` says how it goes. The stacks and their headers are not touched.
6. **Files** (`GET /api/files/list`): a recording has `seeing` (the summary and, when it can be compared, `rel`), and a stack's `from.info` carries the same. The change only adds fields. The screen shows it on the recording's line (seeing against the folder's typical burst, wobble, good frames) and a **Best bursts** toggle ranks the folder's recordings, best first, with the control below.
7. **Stack the best N together** (`POST /api/stack/best {paths}`, `session::stack_best`, `rustflare-stack combine`). The recordings are read as one list of frames (`session::Concat`), ranked together by the same ranking and the best `keep` percent of all of them is stacked into one still: `stacks/<folder of the first>/stack_best<N>_<name of the first>.fits`, listed in the manifest like any stack under the name `<folder>/best<N>_<name>.ser` (a recording that does not exist; its `notes` name the recordings, so *Re-stack* refuses it, as it does for a stack whose recording is gone). The request path is the existing one: a file in `combine-requests/`, read by the watcher, one job at a time, at low priority, while the recorder is idle. The server refuses (409) while the recorder captures or is still writing, and when no stacker runs; it refuses (400) fewer than 2 or more than 50 recordings, a path that is not a recording, and recordings taken with different exposure, gain or orientation after a flip (the sidecar's `Settings`), because a flat, a dark and a brightness match are per setting. The recordings are never changed. Prominence lanes get no black disc: a combined stack has no disc positions.
8. **The control** in Files: *Stack the best [N] of M*, with N at least 2 and at most M, default the larger of 5 and 10 percent of M, taken from the bursts that share the exposure and gain of the best one (the screen says how many it left out).

## Conservative choices the issue left open

- The top 25 percent (the issue says 20 to 30), a good frame at 80 percent of that mean, the 3-burst minimum for a reference: constants in `seeing.rs`, to be moved by looking at real folders.
- Wobble in pixels, no arcseconds; no limb width.
- Ranked by the best frames' detail only, not by a mix with the wobble: the two are shown side by side. A wobbly burst can still have sharp frames, and the stacker aligns the wobble out.
- The seeing pass does not use the configured dark and flat unless the catalog names them (as `stack_one`): it ranks on the calibrated frames, so numbers are as close to the stack's as the settings allow, but a burst measured by the pass and the same burst inside a stack with another flat can differ by a little.
- A burst that exists only as a stack (recording mode *Stack only*) has the summary in its stack's manifest entry and header, and cannot be combined, because its raw frames were not kept. It does not appear in the ranking of recordings.
- The bursts of a folder are compared as listed; nothing deletes or re-orders on its own.

## Alternatives considered

- *Score at record time, in the recorder.* Refused: per-frame work in the engine and a second sharpness measure. The stacker has every frame in hand anyway.
- *Absolute thresholds for "good frames".* Wrong on every other day, filter and exposure, as for the grade; the share of the burst's own best is stable.
- *The ranking score as it is.* Not comparable between bursts (it is relative to each burst's own mean); with the one constant it is.
- *The stack's own `sharp` measure (ADR 0036) as the seeing of the burst.* It exists only after stacking, measures the stack and not the frames, and mixes the number of frames kept with the seeing.
- *Stacking the chosen bursts one by one and averaging the stacks.* Throws away the main point (the best frames of all bursts compete in one ranking) and averages blur in.
- *Writing the summary into the burst's notes file.* The recorder writes and owns it; a second writer on another process is the race the request files exist to avoid.

## Consequences

Bursts of a day can be compared and the best ones combined without opening a recording, on the Pi, between bursts. A combined stack takes the memory of one stack of all the frames (`cache_mb` still bounds the binned cache; the full-size passes read the frames again, as for one long burst): a request of 50 bursts of 500 frames is a long job. The numbers, the 25 percent, the 80 percent and the comparability of `rel` across a whole folder are untested on real data: look at the first real folder and move the constants. Not yet run on the Pi.
