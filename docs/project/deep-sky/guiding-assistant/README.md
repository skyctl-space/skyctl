# Deep sky: the Guiding Assistant and guide corrections (approved 2026-12-23)

The owner approved these screens on 2026-12-23. Static, self-contained HTML: iPad landscape 1180 x 820, night and strict red; the phone shows status only. Built on the approved pages (`../visual/lib.py`, and the sequencer and planning helpers). Open `index.html`; pictures in `shots/` (`-red` for the red theme). A dashed ember outline (button at the foot of a page) marks what is new. **The site, the night, every number and every time are invented** (the objects are real). The server side is [server-design.md](server-design.md). The pages keep the numbers 05 and 06 of the proposal they came from; 01 to 04 are in [../mosaic/](../mosaic/README.md).

## The idea

**A task sheet, said in pictures.** Opened from Monitor > Guiding and from the guide camera in Equipment, beside the guide camera's live picture: **Before** (what must be true, how long, what will move), **Measure** (corrections off: RA and Dec over time with the Dec drift as a trend, the star's dots in a bullseye; seeing, drift, peak to peak and polar error filling in), **Dec backlash** (the star's Dec as a line: north, then south; the dashed line is "no backlash"; the gap at the turn is the backlash, named in seconds), **Results** (three pictures with one number each, a *Now / Recommended* table, *Apply* per line and *Apply all three*). PHD2's measurements and thresholds, our own words.

**Where corrections are set:** the guide camera Inspector in Equipment (a property of this guide camera on this mount, saved like its calibration): Dec guiding, backlash compensation with *Adjust as it guides*, min move RA and Dec, aggressiveness, and a *Measured* line from the last Assistant run.

## Decisions (owner, 2026-12-23)

1. Both screens are approved as drawn.
2. Opening the Assistant during a run pauses the run at the end of the frame being taken; the person resumes it.
3. Corrections live in the guide camera Inspector, not in the plan.

## Safety

Only the backlash test moves the mount (Dec guide pulses of 2.5 s at most; the route is tagged `moves`; Stop motion ends it). Measuring and applying move nothing. An abort, a disconnect or a closed page never leaves corrections off.

## Pages

| Page | What it shows |
|---|---|
| `05-guiding-assistant` | The task sheet's four steps over Monitor, a run paused for it; red for the results |
| `06-guide-settings` | Equipment, guide camera Inspector: North only after the Assistant; Both ways with 240 ms compensation |

## Files

`gen.py` writes the pages (it reads the helpers of `..`), `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs`), `server-design.md` is the data model, API and safety note.
