# Guide log analysis 2: the built screens against the mockups (2027-01-02)

Slice 2 of the build order in [../mockups-guide-log-2027-01-02/README.md](../mockups-guide-log-2027-01-02/README.md): the entries, the folded timeline with its bracket, **Over time**, **This stretch**, the live stretch, and an empty *What happened here*. The pictures are of the built app in headless Chromium (the repository's Playwright, `web/e2e/deepsky-panels-guidelog.spec.ts`, run with `SKYCTL_GUIDELOG_SHOTS=<folder>`), at the mockups' compare size **1180 x 820** in the night theme and in the strict red theme (`-red`), and one phone frame (390 x 844 CSS pixels, drawn at the device's pixel ratio). **The night is the made-up one of the mockups** (19:02 to 22:38 west, 22:47 to now east); the guide logs' answers are played by the test, so the numbers are the mockups' and are the same on every run. The top bar and the run bar are the simulators' own (no optical setup, no plan), not the mockups' running night. Tested on simulators and synthetic logs only.

| Mockup frame | Built | Shots |
|---|---|---|
| 01 frame 1, a tap on a guiding stretch | the pop-over on the Guiding lane | `shots/entry-1-lane.png`, `-red` |
| 01 frame 2, an event opened | the Guiding event's card with its button | `shots/entry-2-event.png`, `-red` |
| 01 frame 3, Monitor's Guiding card | built (*Analyse this guiding*, under More), **not pictured**: the card needs a running guider; the real-guiding test opens it | none |
| 01 frame 4 / 02 live | the live stretch | `shots/live-1.png`, `-red` |
| 02 frame 1 (and 3 at 1180 x 820), a whole stretch | Over time, empty findings | `shots/over-time-1.png`, `-red` |
| 02 frame 2, zoomed | a drag-zoom of about half an hour | `shots/over-time-2-zoomed.png`, `-red` |
| 08 phone | the phone's story, unchanged (no analysis on a phone yet) | `shots/phone-logs.png`, `-red` |

![A tap on a stretch](shots/entry-1-lane.png)
![Over time](shots/over-time-1.png)
![Over time, red](shots/over-time-1-red.png)
![The empty findings are in the right column of the frame above; the zoom](shots/over-time-2-zoomed.png)

## Every difference from the mockups, and why

1. **No Corrections row and no star row (SNR and HFD) under the error plot.** `GET /api/guide/log/analysis` (slice 1) returns the error as a min/max envelope per column and the mean SNR, but no pulses and no SNR or HFD per frame; the star row needs both, and HFD is not in the log at all (decision 10: after the PHD2 Log Viewer check). The plot takes the height instead. *This stretch* says `SNR 38` without the HFD.
2. **One view, and no tab row.** The mockup draws Over time, Scatter, Periodic error and Dithers. The three others are not built (slices 3 and 5), and an unbuilt control is off, not greyed (cohesion decision "unbuilt panels off"; `check-ui-rules` rule 6), so the card shows no view switch. The ″ | px switch stays where it was drawn, in the card's header.
3. **The Guiding lane shows whole stretches, not the lane's own detail.** The mockup's lane has yellow segments (a lost star, RA swinging) and dither diamonds on the full timeline. Built: one band per stretch (green; amber when its RMS is over 1″), tappable, outlined when its pop-over is open. The ◇ of each dither of the stretch being read is on the *folded* lane, inside the bracket; a flip stays on the Mount lane. The five-minute bins of the existing lane are still drawn under the bands.
4. **The bracket has handles that do not drag yet.** The mockup's handles are drawn (the two bars); zooming is a drag across the plot, or *Zoom in* (half the range, for a keyboard), with *Whole stretch* to come back. The zoom shows as a lighter bar inside the bracket. Dragging the handles needs the same zoom state from the timeline's side: a later slice.
5. **Settling is shaded plainly, with no hatching**, and the shade stays (lighter) when it is counted; the legend says "settling, left out" or "settling, counted". The zoom frame of the night theme has settling left out, the red one counted (the mockup's frame 2 counts it).
6. **The zoom frame's range is half an hour around 20:41, the mockup's is a cloud of 18 minutes**, because the pictures are taken with a drag at fixed fractions of the plot; *Shown* is the card's title, as drawn. The numbers in *Shown* are the test's canned ones and do not change with the range (the server computes them; only the frame count follows).
7. **Under the plot, a line**: the words of the mark that was tapped ("20:38 · Guide stars lost: star faded", the log's own words), else "Drag across the plot to zoom". Not in the mockup.
8. **What happened here is an empty state**, one sentence ("Findings come in a later version: ..."), no list and no "2 more". Slice 4.
9. **The event's card has the button only.** The mockup's frame 2 also draws ten minutes of RA and Dec around the event inside the card; not built (it would read the analysis once for a card that most people only glance at). The button opens the stretch zoomed to ten minutes around the event, when the event is inside one.
10. **The folded timeline's right end**: *Back to the story* only; the mockup's ⋯ is on the main card (*Show the log as text*, *Download the log*), not on the timeline's.
11. **The pop-over opens under the lane, centred on the stretch and kept inside the card**; the mockup draws it lower, over the story. Its RMS is the total only (the list of stretches has no RA and Dec split).
12. **Labels follow the page's language**, so "Tonight · 22 Dec · guiding" is one key (`Night of {date} · guiding` for another night), and the clock is the browser's: these pictures use a 24-hour clock (`en-GB`), as the mockups do.
13. **Colours, dashes and shapes** are the mockups': RA `--info` solid, Dec `--warn` dashed, ◇ dither, ⊕ calibration, ⇄ flip, ▲ star lost (its colour in red is the ink, the shape stays). The red theme's known low-contrast inks (dim `#e00000`, greyed `#c00000`) are the palette's, not changed here.
14. **The phone** keeps the story and its event cards as they were: no stretch to tap, no button, no analysis (the reduced view is slice 7).

## Decisions taken in this slice (beyond the README's twelve)

- The entries resolve against a fresh `GET /api/guide/logs` at the moment of the tap (not against a list that may be 30 seconds old); an event takes the stretch that holds its time, else the nearest within ten minutes, else it says "No guiding was logged there." in the story card.
- The Monitor card's link is a button (it no longer leaves the page); the raw text moved to the analysis' ⋯ menu, as decided.
- The live stretch is re-read every 5 seconds while the page is shown, and waits (without asking) while it is hidden.
- The plot's vertical limit is the smaller round number that holds 2.5 times the stretch's RMS or the 97th percentile of the columns, whichever is larger; a spike is clipped at the edge, never scaled into the plot.
- The unit is a session choice (not stored); ″ is off, with its reason, when the guide optics are not known.
- The panel row `ds.guide_log` says "built in part" but its status stays *not started*: the analysis is inside the journal panel (`ds.journal`) and is not a panel of its own, and `check-deepsky-panels` ties that status to being registered.
