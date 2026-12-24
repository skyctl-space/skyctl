# Darks per lane (approved 2026-12-24)

**Status:** the owner approved all the slices (S1 to S5) on 2026-12-24, and all are built (S1 in one pull request, S2 to S5 in a second). Simulators only; not tried on a real camera.

The owner, during an H-alpha session with a prominence recording: "the dark panel doesn't take the darks for the hdr and prominence... we need to improve that". The app kept saying *Stacks are being made without a dark/flat: the dark differs (exposure). Take a dark/flat for these settings in the Camera tab.*, about 15 times in `status.notices`.

Mockup: [mockup.html](mockup.html), pictures in [shots/](shots/) (phone before a recording, phone while the series runs, desktop sheet, phone during a recording with the one message). Read against origin/main at c60d046e.

## What the code does today

- **Lanes.** A prominence recording is two lanes, `disc` at the camera's exposure and `prominence` at that × the factor (default 8), same gain (`web/src/recipe.ts:39-40`); an HDR recording is the person's lanes, each with its own exposure and optional gain and filter (`recipe.ts:41`, presets `BracketLanes.tsx:9-13`). Before each burst the engine sets the lane's exposure and gain (`engine/capture.rs:466-481`) and puts the originals back at the end (`restore_lanes`, `capture.rs:686`). Lane exposures are fixed for a run: nothing changes them automatically. They change only between runs (the prominence lane follows whatever the disc exposure was at Start).
- **Taking a dark** (`cmd_capture_darks`, `engine/cmd_capture.rs:33-50`) takes ONE master at the camera's exposure and gain now; refused while recording (`require_capture_ready`; the sheet says *Stop the recording first*, `calline.why_recording_take`). It becomes the single live-view dark (`capture.rs:927-936`), and its key (`calibration_key`, from `cal_key()`, `engine/calframes.rs:68-84`) goes into its note. ADR 0033 per master: `finish_calibration_frames` (`capture.rs:941`).
- **Matching** (`catalog::choose`, `catalog.rs:50-78`; `calkey::differences`, `calkey.rs:63-106`): a dark must match camera, region, binning, bit depth, gain, offset and exposure within 1 % (`close`, `calkey.rs:41`); temperature over 3 °C is a difference, but a dark that differs ONLY in temperature is applied (`temperature` quality). A flat ignores exposure and temperature but needs the same gain, optical setup and filter. A flat dark is matched to the flat's own exposure (`choose_flat_dark`).
- **The stacker already uses a different dark per lane.** Every burst stacked from memory gets its own `choose_all` from the camera's settings at the burst's end, i.e. the lane's exposure (`engine/afterburst.rs:227-265`). A recording stacked from its file reads its own entry in `catalog.json`, built per file from the file's note (`catalog.rs:303-330`, `crates/stack/src/calib.rs:332-345`), refreshed after every burst file and at the end of a capture (`capture.rs:312`, `769`). So the gap is NOT in applying: the library simply never holds a dark at the prominence exposure, because the sheet only takes the camera's current one.
- **The Camera tab** ("Darks and flats" sheet, `web/src/components/DarksFlats.tsx`): Flat, Flat dark, Dark; the Dark step judges only the camera's settings now (`calibration_library`, `calframes.rs:19-61`), so during a lane recording it flickers between lanes. The deep-sky profile already offers the plan's exposures in a select (`usePlanExposures`, `DarksFlats.tsx:94-100`), one at a time.
- **Why the notice repeats** (`afterburst.rs:363-367`): `notice_key("warning", "notice.stacks_are_being_made_without_a", {w})` after a stack, throttled to once per 10 minutes per reason string (`uncalibrated_warned`, `engine/state.rs:400`). `push_notice` (`engine/events.rs:19-34`) appends with no dedupe (up to 50) and the status bar lists every unacknowledged notice (`StatusBar.tsx:35,54`). A 2.5 hour run gives about 15; a reason that changes wording (`(exposure)` vs `(exposure, temperature)`, or `; the flat differs (gain)` for an HDR lane at its own gain) restarts the clock.
- **Live view:** the preview subtracts the one live dark whatever the exposure (`preview.rs:341`): during lanes, the prominence frames show the disc's dark taken off. Display only.

## Workaround today (no code change)

Not during a recording: a dark needs the cap on, and the app refuses it while recording. Between runs (or after stopping):

1. Note the lane exposures: prominence = disc exposure × factor (for example 1.23 ms × 8 = 9.84 ms); HDR = each lane's ms and gain.
2. Cap on. In the Camera tab set the exposure (and gain) of one lane, open Darks and flats > Dark > Take new > Start dark. Repeat for every lane. Type the exposure exactly: 1 % is the tolerance.
3. Take the disc exposure's dark LAST and leave the camera at the disc exposure: the last dark becomes the live-view dark, and the prominence lane is computed from the camera's exposure at Start.
4. Start the recording again: each burst's stack now finds its own dark, and the warning stops.
5. Stacks already made without a dark: after the recording, Files > the stacks > make again (`POST /api/stack/restack`); the catalogs pick up the new darks by themselves (or `POST /api/catalog/refresh`).

If the disc exposure is changed later (cloud, seeing), the prominence dark no longer fits: repeat step 2 for it.

## The design

1. **The Dark step knows the recording's exposures.** When idle, it lists the exposures of the Record tab's recipe (`recordRequest`: disc and disc × factor, or the HDR lanes with their gains), plus the camera's own exposure when different (the live view). Each row: lane name, exposure, gain, state (Ready, To do, No longer fits with what differs, temperature note for an uncooled sensor). The state per row comes from the server (`POST /api/calibration/check`, tag `read`, body the lanes; answers `choose_all` per lane, the same rule the recorder uses). During a recording the rows come from the running job (`status.capture.lanes`, with what each lane's last stack really got), so the sheet stops flickering and shows the truth.
2. **One cap-on moment.** "Take the missing darks" (or all, with a tick) starts ONE run: `POST /capture/darks {series: [{exposure_us, gain, frames}]}`. The engine takes them back to back, a master per exposure, each saved and read back before its frames go (ADR 0033 per master; Stop keeps the finished ones), then puts the exposure and gain back; the live dark becomes the one at the restored exposure. Two solar exposures at 300 frames each take seconds.
3. **Frames** follow each exposure (`default_dark_frames`, PR #1155), or one number for all; the total frames and time are shown before Start.
4. **Flats:** one flat serves every lane (flats ignore exposure), and the step says so in one line. A lane with its own gain or filter is the exception: today its stacks get no flat (gain and filter are in the flat's key). The flat dark is at the flat's own exposure, the same for every lane.
5. **Temperature:** the series takes all darks within a minute, so they share one temperature. An uncooled sensor that warms later is covered by today's rule (temperature-only differences are applied and said).
6. **Several masters, kept as today:** nothing new on disk; the library already holds many masters and `choose` picks per burst. The live view follows the lane: the engine keeps the fitting masters of the open camera in memory and swaps the preview's dark when a lane sets its exposure (display only).
7. **One warning, not repeated.** The pushed notice goes; the engine keeps per lane what its last stack got (`status.calibration.lanes`), and the page makes ONE status-bar message from it (`calibration.lane_uncovered`, sig = the uncovered lanes), dismissible, back only when the set changes. The event `stack_done` keeps its `calibration` field for the log. Before Start, the Record tab's plan check names a lane without a dark (`recordOnly`), without blocking.

## The owner's decisions (2026-12-24)

1. **No prompt at Start** for a lane without a dark (as recommended): a line in the Record tab's plan check and the status-bar message are enough.
2. **Short exposures:** keep the 1 % exposure match, but **for exposures under 2 ms use the nearest dark** (the requested exposure and the dark both below 2 ms; every other key, gain included, still has to match). Where the dark is not exact, the stack's note and the Dark step's row say which dark exposure was used.
3. **Flats ignore gain:** one flat serves every gain; every other flat key stays. The stack's note says when the flat was taken at another gain. This replaces the "Flats" point 4 of the design above and the flat line drawn in the desktop mockup.

The mockup was drawn before these answers: where it differs, the answers win (the differences of the built screens are listed below).

## Build estimate (slices, each its own pull request)

| Slice | What | Size |
|---|---|---|
| S1 | One warning: per-lane calibration state in the status, the status-bar message, remove the repeated notice (server + `messages.ts`, i18n en/es/fr, a unit test that a 3 hour run gives one message) | 0.5 day |
| S2 | Dark series: `/capture/darks` with `series`, a job that walks the exposures, restores exposure and gain, ADR 0033 per master, Stop keeps finished; engine tests on the simulator | 1 day |
| S3 | `POST /api/calibration/check` (route json, openapi) and `status.capture.lanes` | 0.5 day |
| S4 | The Dark step's lane list and one Take for all (phone and desktop), guide pages, browser tests on both viewports | 1.5 days |
| S5 | Live view's dark follows the lane exposure | 0.5 day |

About 4 days. S1 alone stops the noise and can ship first; S2 + S4 deliver the "one cap-on moment". Tested only on the simulators until the next sunny session.

## Built against the mockup (2026-12-24, simulators, 390 x 844 and 1180 x 820)

What differs, and why:

- **Buttons of the Dark step.** The orange button takes the box's full width, with Choose and Skip on the next line, so it stays one line (the mockup's wrapped to four in a third of a column). Its words are *Take the missing dark* / *Take the {n} missing darks*.
- **Lane names** are the recording's own (`disc`, `prominence`, an HDR lane's name), lower case, not *Disc* and *Prominence*. The camera's own exposure, when no lane has it, is a row *Live view*.
- **A ready row** says the date the dark was taken (with both temperatures when they are known), not *today* and not the file name.
- **The flat line** is *One flat serves every lane: any gain, the same filter and optical setup* (the owner's answer 3 replaces the mockup's exception for a lane at its own gain). The flat dark has no line of its own.
- **Frames per exposure** are *Follows exposure, 50, 100, 300* (the sheet's existing quick numbers). The take panel lists every dark's frames, then the total.
- **The run** shows each dark by exposure and gain, not by lane name (the run knows exposures, and two lanes can share one). The step's number and name stay above it.
- **One message.** Its short text is *prominence lane: stacked without a dark*; the opened bar gives exposure and gain per lane and one closing line. It has *Darks and flats* and *Dismiss* as every message has. It does not say how long the missing dark takes.
- **Before Start** the message is *prominence lane: no dark yet* (on the Record tab only); nothing is asked at Start.
- **Stacks on the Record tab** is a block inside *This recording*, not a card of its own, and appears once a stack is done.

