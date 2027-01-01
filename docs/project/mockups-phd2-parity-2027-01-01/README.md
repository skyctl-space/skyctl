# Star guider, PHD2 parity: mockups M1 to M4 (2027-01-01, waiting for the owner's approval)

Issue #1445; plan [phd2-parity-plan-2027-01-01.md](../phd2-parity-plan-2027-01-01.md), section 10. **No UI pull request of the plan starts before the owner approves these pages** (PR 2.4, 3.1, 4.1, 5.1, 6.2, 7.1, 7.2). Merging this docs pull request is not the approval.

Static, self-contained HTML in the approved deep-sky language: the pages reuse the helpers of the approved Guiding Assistant pages ([../deep-sky/guiding-assistant/](../deep-sky/guiding-assistant/README.md)), which load the sequencer and planning helpers and [../deep-sky/visual/lib.py](../deep-sky/visual/lib.py). No new colour, radius or font size (DESIGN.md); PHD2's names are 12 px faint text, the floor. iPad landscape 1180 x 820 (the size the UI pull requests compare at) and the phone (status only, [design/deepsky.md](../design/deepsky.md)). Open `index.html`; a dashed ember outline (button at the foot of a page) marks what is new. **The site, the night, every number and every time are invented.**

## Pictures

`shots/`, every frame in the night theme and the strict red theme (`-red`):

| Page | Frames | Shots |
|---|---|---|
| `01-corrections` (M1, and the subframes switch) | 1 default view; 2 Advanced, the two axis boxes; 3 the algorithm list; 4 Advanced further down (longest pulses, our guard, subframes); 5 other algorithms; 6 Dec guiding Off; 7 an own min move; 8 subframes greyed | `01-corrections-1.png` to `-8.png`, `-N-red.png` |
| `02-calibration-alerts` (M2) | 1 Monitor, the line in the Guiding card; 2 Equipment, the advice box; 3 the box for an RA rate; 4 a check at the start of guiding; 5 the six lines word for word | `02-calibration-alerts-1.png` to `-5.png` |
| `03-dither-pattern` (M3) | 1 All night, Walk; 2 Spiral, RA only greyed; 3 Monitor, Dither now | `03-dither-pattern-1.png` to `-3.png` |
| `04-subframes` (M4) | 1 the box on the last whole frame; 2 star lost, whole frame | `04-subframes-1.png`, `-2.png` |
| `05-phone` | 1 Alerts; 2 Glance | `05-phone-phone-1.png`, `-2.png` |

## M1. Corrections (guide camera Inspector, Equipment)

Where: the Corrections block of the guide camera Inspector (approved 2026-12-23 as [guiding-assistant/06](../deep-sky/guiding-assistant/06-guide-settings.html), built as `web/src/deepsky/devices/GuideCorrections.tsx`). The default view keeps its size; PHD2's algorithm panes go into **Advanced**, one box per axis, as the plan asks.

| # | Choice | Replaces |
|---|---|---|
| 1.1 | **Aggressiveness leaves the default view** and becomes a parameter of the axis's algorithm in Advanced (RA 70 %, Dec 100 %). In PHD2 it belongs to the algorithm: LowPass and Z-Filter have none, and RA and Dec now differ. Its place goes to the min moves' Auto state. *Alternative for the owner:* keep two fields, *Aggressiveness RA* and *Dec*, in the default view, greyed with a reason when the algorithm has none. | the one *Aggressiveness (%)* field for both axes (`deepsky.corr.aggression`) |
| 1.2 | **Min move RA and Dec stay in the default view** with an **Auto** tag (a pill in the Info tone, a word, not a colour alone) and the value it gives now: *Auto 0.28 px*. The reason line says it follows the guide camera's scale (1.20″/px) and changes by itself with the optics or binning; typing a number makes it your own (no tag) and *Back to Auto (0.28 px)* undoes that. | *Min move RA (px)*, *Min move Dec (px)* as plain numbers (0.15) |
| 1.3 | **One box per axis in Advanced**, headed *RA · how it corrects* and *Dec · how it corrects*: the algorithm (a picker row with our name and PHD2's name small at the right), then **only that algorithm's parameters**, PHD2's range and default said once in the reason line. Parameters of the other algorithms are not drawn: they do not exist for the chosen one (this is not a profile rule; nothing is hidden because of the profile). | *RA hysteresis (%)* and the switch *Dec resists a change of side* in Advanced |
| 1.4 | **The algorithm list** is a pop-over of rows, each with our name, PHD2's name and one line on what it does. RA offers four (PHD2 offers Resist Switch for Dec only); Dec offers five. | nothing (no choice today) |
| 1.5 | **Longest RA pulse, Longest Dec pulse** (50 to 8000 ms, 2500 each), with one line: over Bluetooth the computer cuts each pulse at 400 ms (D4) and says so after 5 cut pulses in a row (PHD2's limit alert). | the one 2500 ms cap (not shown today) |
| 1.6 | **Largest move a frame (px)**, 10 (D2), said as ours, not PHD2's. | *Max move (px)* (5) |
| 1.7 | **Read only a box around the star** (subframes, stage 7.2) under Advanced, greyed with its reason when the guider follows several stars or the camera reports no region of interest. | nothing |
| 1.8 | **Dec guiding off greys the Dec box** with its reason and the place to change it; never hidden. | — |
| 1.9 | Exposure, gain, binning stay at the foot of Advanced; the Advanced fold's closed line says what is inside (*RA smoothed 70 % · Dec resists a change of side 100 % · pulses up to 2.5 s · full frame · exposure 2 s · gain 100*). | the closed line *exposure 2 s · gain 100 · bin 1 · RA hysteresis 10 % · resist switch Dec* |

Control count before Advanced: 9, as before (Dec guiding, backlash, Adjust, two min moves, Calibrate again on the calibration line, Guiding Assistant, Stop guiding, the fold): Aggressiveness leaves, the calibration line's Calibrate again (built in the Inspector today) is drawn.

### The words (M1)

PHD2 jargon is renamed in plain words; the PHD2 name is shown small beside it (`PHD2: …`) so a PHD2 user finds their setting. Where our word is PHD2's word, no small name is shown.

| On screen | PHD2's name (shown small) | Range, default | Said under it |
|---|---|---|---|
| Dec guiding: Both ways, North only, South only, Off | Dec guide mode: Auto, North, South, Off | — | unchanged (`deepsky.corr.why_*`) |
| Min move RA / Dec, *Auto 0.28 px* | Minimum Move, smart default | 0 to 20 px; Auto = max(0.1515 + 0.1548 / scale, 0.15) | "Auto follows the guide camera's scale, 1.20″/px here: it changes by itself with the optics or the binning. Type a number to use your own." |
| **Smoothed** | Hysteresis (algorithm) | — | "A share of the error, blended with the last correction. PHD2's choice for RA." |
| Aggressiveness | Aggressiveness | 0 to 200 %, 70 % | "0 to 200 % of the error; 0 to 99 % of the last correction kept in the next. PHD2's defaults: 70 %, 10 %." |
| Last one kept | Hysteresis (parameter) | 0 to 99 %, 10 % | (same line) |
| **Resist a change of side** | Resist Switch | — | "Corrects only when the star keeps going one way; a big jump switches at once. PHD2's choice for Dec." |
| Aggressiveness | Aggressiveness | 1 to 100 %, 100 % | "1 to 100 %. A big jump is 3 times the min move." |
| Switch at once on a big jump | Fast switch for large deflections | on | (same line) |
| **Follow the trend** | LowPass2 | — | "The trend of the last 10 frames, not each frame. Short exposures, a steady mount." |
| Aggressiveness | Aggressiveness | 0 to 100 %, 80 % | "A jump over 4 times the min move is corrected at once and starts the trend again." |
| **Follow the trend, older** | LowPass | — | "The middle of the last 11 frames plus their slope. For PHD2 users who had it." |
| Weight of the slope | Slope Weight | 0 to 20, 5.0 | "Never more than the error itself." |
| **Filter out the seeing** | Z-Filter | — | "A smooth filter over the frames the seeing lasts. Short exposures in poor seeing." |
| Seeing lasts (frames) | Exposure Factor | 1 to 20, 2.0 | "At 2 s a frame, 2.0 smooths over about 4 s. Changing it starts the filter again." |
| Longest RA pulse / Longest Dec pulse | Max RA duration / Max Dec duration | 50 to 8000 ms, 2500 | "50 to 8000 ms, as PHD2. Over Bluetooth the computer cuts each pulse at 400 ms; a line says so when it happens 5 times in a row." |
| Largest move a frame (px) | — (ours) | 10 | "Ours, not PHD2's: a frame that says the star jumped further is not acted on." |
| Read only a box around the star | Use Subframes | off | "Faster frames and less USB traffic; the whole frame is read at the start, after a lost star and once a minute for the picture." |

Ranges and defaults are PHD2's dialog values at the pinned commit (`guide_algorithm_*.cpp`, `scope.cpp:47-51`). The plan's section 1 keeps the algorithm names "descriptive"; this mockup proposes our plain names first with PHD2's beside them. **Question for the owner:** plain names first (as drawn), or PHD2's names first with ours as the explanation.

## M2. Calibration advice

| # | Choice | Replaces |
|---|---|---|
| 2.1 | **Advice, never a refusal.** A triangle and one amber line (the Warn tone, a shape and a word with the colour), "Guiding works; this is advice." Our refusals stay as they are, a Bad line with a diamond (the last row of frame 5). | nothing: today only the refusals exist |
| 2.2 | **Monitor > Guiding card**: one line under the numbers, the short sentence and *What to do*, which opens the guide camera Inspector in Equipment at the advice. | — |
| 2.3 | **Equipment > guide camera Inspector**: the calibration's numbers (rates, steps, angle) and an advice box: the short line as its title, what it means, **What to do**, *Calibrate again* (plain) and *Keep it* (ghost: closes the box; the line stays with the calibration until the next one). No ember button (the run bar keeps the one primary). | the one line *Calibrated 22:58, west of the pier* |
| 2.4 | **Status bar**: the line once, as a warning notice (Notice Tone Rule: Warn), from `messages.en.json` (`notice.guide_cal_*`). No nagging: nothing at a session start for an old calibration (owner rule), nothing repeated. | — |
| 2.5 | **The guide log's header** keeps the line as PHD2's `Last Cal Issue`. | — |

### The words (M2)

| Code | The line | What it means | What to do | When |
|---|---|---|---|---|
| steps | Few steps in RA (3): the rates are rough | RA moved its 25 px in 3 steps; 4 or more give a steady rate. Guiding works. | Calibrate again. If it happens again, the mount's guide speed is faster than the computer thinks: check it in the mount's settings. | after a calibration |
| square | Axes 14° from square | RA and Dec should move the star at right angles. 14° off usually means Dec backlash, or the star moved during the Dec steps. Guiding works, less well. | Calibrate again. If it stays, measure the Dec backlash with the Guiding Assistant. | after a calibration |
| ratio | RA rate off by 24 % for this declination | At Dec +32° RA should move the star at 0.85 of the Dec rate; it moved at 0.64. Usually the declination was wrong, or RA and Dec guide at different speeds. | Check that the mount says where it points (Monitor shows Dec +32°), then Calibrate again. | after a calibration |
| changed | Dec rate 27 % away from the last calibration | Same guide camera, same angle, yet Dec moves the star at a different rate. A changed guide speed, a slipping clutch or Dec backlash. | Check the guide speed and the Dec clutch, then Calibrate again. | after a calibration |
| speed | The guide speed changed since the calibration (0.5× to 0.9×) | The pulses would be the wrong length: corrections too big by 80 %. | Calibrate again, or set the guide speed back to 0.5× in the mount. | when guiding starts |
| high | Calibrated at Dec +68°: calibrate again nearer the equator | So far from the equator RA barely moves the star, so its rate is rough, and it is not scaled for other targets. | Before the night: Go to a star within 20° of the equator and Calibrate there. | when guiding starts |

The thresholds are PHD2's (plan stage 3): fewer than 4 RA steps or 1 to 3 Dec steps; more than 12.5° from perpendicular (over 25° stays our refusal); the RA/Dec rate against cos(dec) off by more than 0.20 (Dec known, within 60°); more than 20 % from the last calibration at the same scale and an angle within 5°; guide speed more than 5 % off; calibrated above 60°. Each line is one key with named parameters (`{steps}`, `{deg}`, `{pct}`, `{dec}`, `{from}`, `{to}`), en, es and fr.

## M3. Dither pattern

| # | Choice | Replaces |
|---|---|---|
| 3.1 | **Dither pattern: Walk, Random, Spiral** in Night > All night > Advanced, beside the dither distance and settle ([sequencer/06](../deep-sky/sequencer/06-all-night.html), the approved place for dither settings). **Walk is the default** (D8). Three tiles, each with a small picture of ten dithers (the same picture in every language), the name and a second line: *ours, the default*, *PHD2: Random*, *PHD2: Spiral*; one sentence under them says the chosen one. | no choice (the walk of ADR 0077 only) |
| 3.2 | **RA only**, PHD2's switch, under the pattern. With Dec guiding Off it is on and greyed, with the reason and the place (Equipment > Guide camera). With North only or South only it stays free: Dec still dithers and guides both ways until the settle ends (PHD2's rule, plan stage 6). | — |
| 3.3 | **Dither now** (Monitor > Guiding) follows the plan's pattern and distance when a plan is loaded, the walk otherwise; a line under the buttons says which ("Dither 10″ by the plan's walk · 14 done, all settled"). **Question for the owner:** is that right, or should the pattern be a guider setting (Equipment > Guide camera, as in PHD2) that the plan uses? | the line *Dithers: 14, not settled: 0* |

Words: *Walk*: "each dither a short step from the last, never far from the start, in the same order every night (seeded). Frames of a target land on different pixels." *Random*: "anywhere in the circle each time, as PHD2 does by default; the draws are logged so a night can be replayed." *Spiral*: "a square spiral out from the start, one step at a time, starting again when guiding starts; kept inside the guide frame." *RA only*: "Dithers move RA and Dec. RA only leaves Dec alone." Greyed: "On and greyed: Dec guiding is Off (Equipment > Guide camera), so a dither cannot move Dec."

## M4. Subframes, the picture

| # | Choice |
|---|---|
| 4.1 | With *Read only a box around the star* on, the guide camera's Live view keeps **the last whole frame, dimmed**, with **the box drawn and live** (about 70 px: PHD2's rule, twice the 15 px search region plus a margin, fitted to the camera's limits). Chips: *Reading a box of 70 px around the star*, *Whole frame 0:41 ago*. |
| 4.2 | **N for the whole frame: once a minute** (every 30 frames at 2 s). **Question for the owner:** a time (once a minute) or a count of frames. The whole frame is also read at the start, for a calibration, after a dither that leaves the box, and at once when the star is lost (frame 2: the box dashed, a Warn chip, the status line). |
| 4.3 | The Guiding card does not change (the graph and numbers do not depend on it). |

## Phone

Status only: nothing of M1 to M3 is edited on the phone. Alerts shows the advice with the same words as the status bar and says where to act ("Equipment > Guide camera, on an iPad or a laptop"); Glance's guiding card has the advice line and one read-only line with the dither pattern, the two algorithms and the min move state.

## For the build (rules the UI pull requests keep)

- **No literal text in `web/src`**: every word above becomes a key (`deepsky.corr.*`, `deepsky.guiding.*`, `seq.insp.*`), one sentence one key with named parameters, en, es and fr with French typography; the PHD2 names are keys too (`deepsky.corr.phd2_name` with `{name}`), the algorithm names are kept untranslated inside the parameter.
- **Greyed with a reason, never hidden** (ADR 0021): the Dec box with Dec guiding Off, RA only with Dec guiding Off, subframes with several stars or no region of interest. The only thing not drawn is the parameters of an algorithm that is not chosen (they do not exist for it).
- The glossary gets *Resist a change of side (Resist Switch)*, *Min move (Auto)* and *Dither pattern* (`glossary.json`); `docs/guide/` is updated with each UI pull request.
- Each UI pull request shows the built screen beside these shots at 1180 x 820 and lists every difference.

## Questions for the owner

1. Plain names first with PHD2's small (as drawn), or PHD2's names first?
2. Aggressiveness out of the default view into each axis's algorithm (1.1), or two fields kept in the default view?
3. Dither pattern: a rule of the night (as drawn) or a guider setting the plan uses (3.3)?
4. Subframes: a whole frame once a minute, or every N frames (4.2)?

## Files

`gen.py` writes the pages (`python3 gen.py`), `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`), `shots.txt` lists the pages and their frames.
