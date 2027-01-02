# Guide log analysis, slice 4: What happened here, built beside the mockup (2027-01-02)

Built from `docs/project/mockups-guide-log-2027-01-02/` page 6 (frame 1 and the rules of frame 2), at 1180 x 820, night and red. Simulators and synthetic logs only; the made-up night of the browser test plays the server's answer.

| Built | Mockup |
|---|---|
| `shots/findings-1.png`, `findings-1-red.png` (first finding read in full, its moment outlined on Over time) | `shots/06-what-happened-1.png` |
| `shots/findings-2.png`, `findings-2-red.png` (three findings, each a line and its link) | `shots/06-what-happened-1.png` |

## Differences, and why

1. **The column holds one finding read in full, or three as lines.** The card under *This stretch* has room for about 1.5 findings in full at 1180 x 820, so a finding is a line (its sentence and its *Show* link) and one at a time is opened: the first, or the one *Show* opened, or the one whose sentence is tapped. The mockup drew the second finding's evidence below the first; at this height it cannot fit without scrolling inside the card.
2. **No times inside the sentences.** The mockup's "lost at 20:38" and "at 21:05" are not in the text: the server words a finding from a key and parameters and the clock of the page is the browser's, so the moment is in the link (*Show 21:10 to 21:31*, *Show 20:38*) instead.
3. **The links to other screens ("Polar alignment · Dec guiding") are not there.** The advice is plain text; the deep links would need the Equipment sections' anchors, which this slice does not add.
4. **"3 more" is a button under the list** (*N more* / *Fewer*), not a label in the header; an opened finding stays on the list whatever its place.
5. **The moment is outlined on the plot, not drawn as the mockup's bracket with handles** (the bracket with handles is the timeline's, slice 2's gap); a range finding zooms Over time to the finding with a quarter of its length on each side (at least a minute); a dither finding opens the Dithers view with that dither picked.
6. **No finding mentions a HFD.** The log has none: the star finding says *cloud?* as a question, with the SNR it saw.
7. **Corrections and star rows under the plot** are still missing (slice 2's gap).
8. The mockup's 13 rules are five here (decision 6): the other eight wait for real logs.

## What each rule needs in the log, and what it does not say

See the module `crates/tracking/src/guidefindings.rs` (thresholds are named constants, first guesses) and `docs/guide/deep-sky.md`. Polar alignment needs the calibration's Dec rate and the pixel scale in the log (ours write both), and stays silent when Dec is guided one way by design. A finding says "may" where the evidence is indirect.
