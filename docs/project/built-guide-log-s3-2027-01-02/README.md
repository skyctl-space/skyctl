# Guide log analysis, slice 3: Scatter with histograms, and Dithers (built, 2027-01-02)

Slice 3 of the build order in [the mockups](../mockups-guide-log-2027-01-02/README.md), on the server of slice 1 and the Logs analysis of slice 2 ([built-guide-log-s2](../built-guide-log-s2-2027-01-02/README.md)). Tested on simulators and on made-up logs only; no real night has been read.

Screenshots at 1180 x 820, night and red (each with `-red`), taken by `web/e2e/deepsky-panels-guidelog.spec.ts` (`SKYCTL_GUIDELOG_SHOTS=<folder>`), beside the mockup's frame:

| Built | Mockup |
|---|---|
| `shots/scatter-1.png`, `shots/scatter-1-red.png` | [`03-scatter-2.png`](../mockups-guide-log-2027-01-02/shots/03-scatter-2.png), [`-red`](../mockups-guide-log-2027-01-02/shots/03-scatter-2-red.png) |
| `shots/dithers-1.png`, `shots/dithers-1-red.png` | [`05-dithers-1.png`](../mockups-guide-log-2027-01-02/shots/05-dithers-1.png), [`-red`](../mockups-guide-log-2027-01-02/shots/05-dithers-1-red.png) |

![Scatter, built](shots/scatter-1.png)
![Dithers, built](shots/dithers-1.png)

The night is made up by the test (600 frames, twelve dithers every 17 minutes, the seventh gave up at 60 s), so the numbers are not the mockup's. What the test box shows outside the card (the "Cannot start" run bar, the beta badge) is the simulator's state, not a difference of the screen.

## What is built

- **Server** (`skyctl_tracking::guideanalysis`, `GET /api/guide/log/analysis?view=scatter|dithers`, plus `points=`): the three views share the stretches, the summary and the events; `series` is answered for `time` only, `scatter` and `dithers` for their view.
  - *Scatter:* the counted frames as `[ra, dec]` in pixels (every n-th above `points`, 1500 by default, 5000 at most, and the worst frame always; `decimated` says so), the RMS ellipse (second moments about the origin, the same sum as the RMS: semi-axes, the long axis's angle from RA, elongation long over short, `null` with no short axis), and for each axis a 31-bin histogram over one shared range (plus and minus four RMS of the wider axis) with `gauss`, the counts a zero-mean normal of that axis's RMS would put in each bin. It follows the settling switch.
  - *Dithers:* each dither with its move, outcome (`settled`, `gave_up`, `unfinished`), settle time (from the dither to the frame the end was logged after), frames to settle, peak distance from the lock, the `Settle rule` line logged before it, `met_rule`, and the curve (distance from the lock of each frame after it). `met_rule` is true when the guider logged it complete, within the timeout (one frame of slack) **and** every measured frame of the last settle-seconds before the end is inside the tolerance: the frames judge, not only the guider's word.
- **Web:** the view tabs (Over time, Scatter, Dithers), Scatter and Dithers as drawn; This stretch, the ″ | px switch and *Leave out settling* are the same on every view; the zoomed range carries over to the other views (and says *Shown*).
- **Glossary:** *RMS ellipse*, *Elongation*, *Settle rule* (en, es, fr; the manual's glossary page regenerated). `docs/guide/deep-sky.md`, `panels.md`, `docs/reference/api.md`, the openapi and the route table updated. The api-shapes goldens did not change: the recorded one is the error answer for a name that is not a guide log.

## Differences from the mockup, and why

### Both views
1. **Periodic error is not a tab** (it is not built); the tabs are Over time, Scatter, Dithers.
2. **The selected tab and the selected unit show a check mark** (the shared *Segmented* control, used everywhere in the deep-sky screens); the mockup draws a filled button only.
3. **The legend is shared with Over time** and changes with the view (RA, Dec and *RMS ellipse* on Scatter; *settled* and *gave up or did not hold the rule* on Dithers). The mockup puts the settling note on the legend's line; here it is a line of its own under it.
4. **No findings** ("What happened here" is still the empty state of slice 2; findings are slice 4), so the mockup's findings about dithers and the ellipse are absent.
5. **The ″ | px switch applies to every axis and label**; in pixels the Dithers table shows pixels only.

### Scatter
6. **The histograms' range is plus and minus four RMS of the wider axis** (the mockup's is fixed at 2.5″), shared by RA and Dec so their widths compare; 31 bins. Dec's bars are dashed outlines in warn as drawn; the bell is dashed white.
7. **The rings are round steps chosen by the plot** (two to four of them), labelled along the diagonal; the mockup's are 1″ and 2″.
8. **The settling and lost-frames note sits above the plot** with two *i* buttons (RMS ellipse, Elongation) after it; the caption under the histograms is the mockup's text with the angle and elongation filled in. When every frame lies on one line (no short axis) the caption says so instead of giving an elongation.
9. **The ellipse's angle is the long axis from RA, counter-clockwise towards +Dec**, in whole degrees in the caption.
10. **The points are one colour** (`--info`, 75 % opaque); the mockup's are the same; in the red theme the ink is the red ink.
11. **When more frames than points are asked for, a line says "N of M frames drawn"** instead of the settling note (the mockup does not draw that case).

### Dithers
12. **The right column is not replaced**: the mockup's Dithers view swaps *This stretch* for a *Dithers* card (11 of 12, settle time, the rule, time spent, the move). The brief for this slice keeps *This stretch* on every view, so that summary is a strip above the plot (the big "11 of 12 settled within 60 s", then one line: settle time, time spent, rule, move). The *What happened here · dithers* card is slice 4.
13. **The table scrolls inside the card** (sticky header) and lists every dither; the mockup shows eight and a line "4 more under the table". The mockup's second note (the frame after a dither that gave up waited and the run started it anyway) is not built: the log does not say when the run went on; the line under the table says instead that the settling switch does not change this view.
14. **A dither that gave up says "gave up at 60 s" only**, not "settled at 70 s": the guider's log has no later settle for it; the server does not guess one. A dither logged as settled whose frames do not hold the rule, and a dither with no end in the log, have their own wording and shape (▲, ●).
15. **Show** draws that dither's curve in the accent and selects its row; it does not jump anywhere (the mockup's *Show* links are not specified beyond that).
16. **The curves' axes are round**: seconds to the timeout or the longest settle, distance to a round number over the largest peak, in the unit chosen (the mockup's is 80 s and 8 px). Curves that ended well before the timeout simply stop; a settled curve is thin and blue, a bad one thick and warn (dashed in the red theme).
17. **Time is said as the rest of the app says it** (`durationText`: "60 s", "3 min"; a whole stretch as "3 h 36"); the mockup's "3 min 40" keeps no seconds here.
18. **Every curve is the server's own samples, one point per guide frame** after the dither (at most 150 per dither, evenly thinned). A dither that gave up is a real, noisy curve that stays above the tolerance; it is a straight line only when the log has two frames for it (the test's made-up night has a frame every 2 s). There is no interpolation between frames.

## Decisions taken overnight, for the owner's review

- The scatter draws the counted frames, so *Leave out settling* removes a settle's frames from it, as for the RMS (the brief: settling follows the switch). The dither view is not filtered by it (it is made of settling frames); the note says so.
- `met_rule` is judged by the frames (above) rather than taken from the guider's `Settling complete`; a dither the guider called settled can therefore show as not holding the rule. The summary's "N of M settled" counts the ones that held it (or had no rule in the log).
- The histograms' bell has the axis's own RMS about zero, not about the mean, so a bias shows as a shifted histogram against a centred bell.
- The views are one route with `view=`, not three routes; `series` is left out of the answers of the other views (the folded timeline and This stretch need only `summary` and `events`, which all views carry).
- The zoom applies to all three views; its buttons (*Zoom in*) exist on Over time only, *Whole stretch* on every view while zoomed.

## Consistency of the numbers (fixed after review)

- **Every number of the Scatter page is of one selection.** The histograms' RMS, the ellipse's axes and *This stretch* are the same frames with the same settling choice: the server makes the histograms and the summary from the same counted frames, and `every_number_of_the_scatter_is_the_summary_of_the_same_selection` (`guideanalysis.rs`) checks, with settling left out and counted, that each axis's histogram RMS equals the summary's RA and Dec, that the ellipse's axes hold the summary's total, and that the frame counts agree. The test's made-up answers now derive the summary from the scatter's own points, and the browser test reads the histogram titles against *This stretch* in both units and with both settling choices.
- **The first screenshots were wrong because of the screen, not the numbers**: while another view's answer was being read, *This stretch* kept the last answer of the stretch even when it had been read with the other settling choice, so the switch, the caption and the note could disagree. It now keeps a previous answer only when it was read with the same settling choice, and the browser test asserts the switch, the scatter's caption and the settling note together in both states.
