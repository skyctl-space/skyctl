# Guide log analysis, slice 5: Periodic error, built beside the mockup (2027-01-02)

Built from `docs/project/mockups-guide-log-2027-01-02/` page 4 (frames 1 and 2) and decision 9, at 1180 x 820, night and red. Simulators and synthetic logs only; the made-up night of the browser test plays the server's answer (a 7.2 minute swing of 2.9 arcsec and two smaller ones, over 216 minutes).

| Built | Mockup |
|---|---|
| `shots/periodic-1.png`, `periodic-1-red.png` (no worm period marked) | `shots/04-frequencies-1.png` |
| `shots/periodic-2.png`, `periodic-2-red.png` (a period marked) | `shots/04-frequencies-2.png` |

## Differences, and why

1. **No "What happened here" sentence about periodic error.** The mockup's first finding (RA swings every 7.2 minutes) and the RA drift line are rules of the other eight, which wait for real logs (decision 6); the column is the same five-rule column on every view, as the design says.
2. **A legend row above the plot says RA** (the view has no Dec line); the mockup has no legend row.
3. **No time axis under the unguided RA**, as in the mockup; the scale is said inside the plot (`±4″ · 216 minutes of the stretch, drift left in`), the mockup's own line with the minutes counted from the log.
4. **Peak labels sit at the top of each peak** and carry the period and the amplitude; the share of the variance is in the label's tooltip. With no peak above what noise would give, the plot says so.
5. **Mark a period…** opens a small inline form (minutes, *Mark*, *Clear*, *Cancel*) where the mockup draws only the link. The period is kept in this browser, for this mount (the mount's name in the log), not on the box.
6. **The marked line** is dashed in the accent colour with its label to the left of the line and below the title, so it never covers the peak's own label on the right.
7. **Without the calibration's RA rate in the log** the two plots are drawn empty and greyed with the reason under them (the mockup draws only the good case); a stretch under 5 minutes says it is too short.
8. **The periodogram's horizontal axis** runs from 30 s to half the stretch, so a long stretch shows periods beyond the mockup's one hour (labels `30 s` to `60 min`).
9. The help marks (glossary *Periodic error* and *Worm period*) sit beside the title and the worm line.

## What the numbers are, and what they are not

The unguided RA adds back to each frame's RA error every correction sent before it (the pulse time times the calibration's RA rate, the `xRate` of the `Mount = ...` line written at each `Guiding Begins`). It is approximate: the rate is the calibration's, at the declination it was made at. The periodogram is Lomb-Scargle in its least-squares form; periods run from 30 s to half the stretch. See `crates/tracking/src/guideperiodic.rs`.
