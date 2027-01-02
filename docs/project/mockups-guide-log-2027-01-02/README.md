# Guide log analysis in Logs: mockups for the owner's review (2027-01-02)

**Status: proposed, not approved.** The owner asked (2027-01-01) for an analyser of the star guider's log, properly integrated into the deep-sky **Logs** screen. These pages are the design only: no product code. Merging this docs pull request is not the approval; no UI pull request for it starts before the owner answers the decisions below.

Static, self-contained HTML in the approved deep-sky language. The pages reuse the helpers of the approved Guiding Assistant pages ([../deep-sky/guiding-assistant/](../deep-sky/guiding-assistant/README.md)), which load the planning and sequencer helpers and [../deep-sky/visual/lib.py](../deep-sky/visual/lib.py): no new colour, radius or font size (DESIGN.md). The Logs screen drawn is the approved one ([visual/10-logs](../deep-sky/visual/10-logs.html), built as `web/src/deepsky/logs/`, panel `ds.journal`). Laptop 1280 x 800, one frame of the main views also at the compare size 1180 x 820, and the phone 390 x 844 (status only, [design/deepsky.md](../design/deepsky.md)). Open `index.html`; a dashed ember outline (button at the foot of a page) marks what is new. **The night, every number and every time are invented; no real log was used.**

Read with [guide-log-and-test-framework-design-2026-12-14.md](../guide-log-and-test-framework-design-2026-12-14.md) (sections A.1 and D; its `rfgl` format was never built: what exists is PHD2's text format, below).

## Pictures

`shots/`, every frame in the night theme and the strict red theme (`-red`):

| Page | Frames | Shots |
|---|---|---|
| `01-entry` | 1 the Guiding lane tapped; 2 an event opened (star lost); 3 Monitor's Guiding card; 4 where they land (the live stretch) | `01-entry-1.png` to `-4.png` |
| `02-over-time` | 1 a whole stretch, a finding selected; 2 zoomed to a cloud, settling counted; 3 frame 1 at 1180 x 820 | `02-over-time-1.png` to `-3.png` |
| `03-scatter` | 1 scatter, ellipse, histograms; 2 at 1180 x 820 | `03-scatter-1.png`, `-2.png` |
| `04-frequencies` | 1 unguided RA and its periodogram, worm period unknown; 2 a period marked | `04-frequencies-1.png`, `-2.png` |
| `05-dithers` | 1 every settle against the rule | `05-dithers-1.png` |
| `06-what-happened` | 1 a finding opened; 2 the rules, word for word | `06-what-happened-1.png`, `-2.png` |
| `07-other-log` | 1 Open a guide log; 2 a PHD2 log labelled as theirs; 3 its periodic error with a known worm period | `07-other-log-1.png` to `-3.png` |
| `08-phone-and-states` | 1-3 phone: Logs, one stretch, no guiding; 4 no guiding tonight; 5 a log still being written; 6 reading a long log | `08-phone-and-states-phone-1.png` to `-3.png`, `-4.png` to `-6.png` |

![The entry from the Guiding lane](shots/01-entry-1.png)
![A stretch over time](shots/02-over-time-1.png)
![Scatter and histograms](shots/03-scatter-1.png)
![Periodic error](shots/04-frequencies-1.png)
![Dithers](shots/05-dithers-1.png)
![What happened here](shots/06-what-happened-1.png)
![Their PHD2 log](shots/07-other-log-2.png)
![The phone](shots/08-phone-and-states-phone-2.png)

## The shape

The analysis is **not** a new rail item, a window or a second log screen: it opens **inside Logs**, where the night is already told. The timeline folds to its Guiding lane (the stretch being read is a bracket with handles), and below it one card with four views (**Over time**, **Scatter**, **Periodic error**, **Dithers**) and a right column that is the same on every view: **This stretch** (the big RMS number, then RA, Dec, peak, frames, lost, dithers, the star, and the *Leave out settling* switch) and **What happened here** (findings). *Back to the story* unfolds the timeline. The page never scrolls (ADR 0022). Colours and dashes are the Guiding card's (RA `--info` solid, Dec `--warn` dashed), so the red theme still tells the axes apart; every state has a shape with its colour (▲ Warn, ● Info, ✓ OK; ◇ dither, ⊕ calibration, ⇄ flip).

A **stretch** is guiding from a start to a stop: a calibration, a flip or a stop ends one (tonight: 19:02 – 22:38 west, 22:47 – now east).

## What each screen answers, and the data it needs

"Exists" means it is in main today; "missing" is what the build has to add.

| Screen | The question it answers | Needs | Exists | Missing |
|---|---|---|---|---|
| 1 The entry | "How did the guiding go at that moment?" from wherever the person is | the stretches of a night with their times and RMS; the event's time; the Guiding card's current stretch | the guide log `logs/<day>/guide-<local time>.log` (PHD2 text, `crates/tracking/src/guidelog.rs`, `engine/star_log.rs`), listed by `GET /api/debug/logs`, served raw by `/api/debug/internal/<day>/<file>` (tag `debug`); the journal's events and the timeline's Guiding lane (`ds.journal`, `/api/guide/samples` for the last 30 min) | a `read` route that lists guide logs by day **with their stretches** (start, end, side of the pier, RMS); the journal's Guiding events carrying the stretch they belong to |
| 2 Over time | "Was it good, and when was it not?" | per frame: time, RA and Dec error, pulses (ms and direction), SNR, lost; events: dither, settle start and end, star lost and back, calibration, flip | every frame row (`FrameRecord`: raw and guide distances, pulses, mass, SNR, error code); `INFO:` lines for stars lost, replaced, back, settle start, settle end (settled or failed), dither, camera lost and back; `Calibration Begins` sections | **HFD per frame** (PHD2's row has no column for it); **a flip line** (today a flip shows only as a new `Guiding Begins` with the other side); pause and resume; a parameter change (`Guiding parameter change`, PHD2's line); an analysis route that answers a range decimated to the screen's width |
| 3 Scatter | "Is the error round, and is it the seeing?" | RA and Dec error per frame, settling flags | the frame rows, settle start and end | nothing beyond the analysis route |
| 4 Periodic error | "Does the mount have periodic error, at what period?" | the RA error plus the effect of every RA pulse (pulse ms times the calibration's RA rate), the stretch's length, the worm period | the rows and the pulses; the calibration's RA rate **when the calibration was made in this process and written in the same file** | **the calibration in force at each `Guiding Begins`** (PHD2 writes `RA = … px/ms, Dec = …`; a restored or turned-over calibration is written nowhere today); the worm period of the mount (no table exists) |
| 5 Dithers | "Did the dithers settle, and how much time did they cost?" | each dither's time and move, settle start and end, **the settle rule** (distance, time, timeout) | `INFO: DITHER` with the move and the new lock, `SETTLING STATE CHANGE` complete or failed | **the settle rule in the log** (PHD2's `Settle … px for … s, timeout … s` style line at each `Guiding Begins` and when it changes) |
| 6 What happened here | "What went wrong, and what do I do?" | everything above, plus the algorithms' parameters and the longest pulse per axis | the rows and events | **the algorithms and their parameters** (PHD2's `X guide algorithm = …` lines), the longest pulses, the Dec guide mode, at each `Guiding Begins`; a rules engine (none exists) |
| 7 Another log | "What does my friend's PHD2 night say?" | a PHD2 log read without storing it | the PHD2 reader `crates/tracking/src/phd2/log.rs` (header, algorithms, `INFO:` lines, rows, `DROP` rows; never fails, reports problems) | a route (or a browser reader) that takes a file, and the analysis on an imported log; the label *theirs* on every view |
| 8 Phone and states | "Is it fine?" on a phone; an empty night; a log still being written | the same analysis, reduced | the story on the phone (More › Logs, read only) | the reduced view; a live analysis of a stretch still open (re-read the growing file) |

### Routes proposed (in `crates/server/data/api-routes.json` when built)

- `GET /api/guide/logs` (tag `read`): this computer's guide logs by day (the 14 days the logs are kept, `logs.rs` `MAX_DAYS`), each with its stretches `{id, start_utc, end_utc | null (still open), pier, rms_arcsec, frames, lost, dithers}`.
- `GET /api/guide/log/analysis?log=<id>&stretch=<n>&from=&to=&settling=exclude|include&width=<px>&view=time|scatter|periods|dithers` (tag `read`): the numbers of *This stretch*, the series decimated to `width` columns (the largest error per column, never an average), the events, and `findings: [{key, tone, params, from, to}]` (keys of `messages.en.json`, so the sentences translate). The same answer is what an agent reads and what a test checks.
- `POST /api/guide/log/analysis` with a PHD2 log as the body (tag `read`: nothing is stored, the file is parsed, answered and dropped; a size cap, e.g. 50 MB), for *Another log*.

## The rules of *What happened here* (page 6, frame 2 word for word)

Thirteen, proposed; every threshold is a starting point to tune on real logs. **A finding is advice: the computer changes no setting because of one.** Warn ▲: polar alignment (Dec pulses one way with a drift), RA corrects too hard (oscillation every 2 frames), Dec corrects too hard, the star faded or was lost (cloud when the HFD rises, a swap when it jumps), a dither did not settle, Dec backlash, pulses at their limit, gusts, the calibration after a flip (the design's D.5 rule), the mount did not answer. Info ●: periodic error, seeing-limited (the OK line, said last when nothing else applies), stars would be elongated. At most three show at once; a Warn finding also becomes one line of the night's story; none goes to the status bar while a run goes on (no nagging).

## Credit

Three views follow **PHD2 Log Viewer** (Andy Galasso's, BSD licence), from its public ChangeLog only, no code read: the scatter plot with an ellipse and an elongation statistic (0.6.5), the frequency analysis with a periodogram (0.6.0, 0.6.1), the option to "undo" RA corrections to see the unguided RA (0.6.2), and the RA and Dec drift (0.6.0). Excluding ranges by hand is in it too (0.3.2); leaving settling out by default is ours. The note goes in the guide's page for the view when it is built.

## Decisions for the owner (each with a recommendation)

1. **Where the analysis lives.** Inside Logs, the timeline folded to the Guiding lane, four views and a right column (as drawn). *Alternatives:* a task sheet over Monitor, or a rail item of its own. **Recommended: inside Logs.**
2. **The three entries** (page 1): a tap on a stretch of the Guiding lane, *Open in the guide analysis* on a Guiding event, and Monitor's Guiding card. **Recommended: all three.**
3. **The Guiding card's *Guide log* link** becomes *Analyse this guiding* (opens Logs on the stretch running now); the raw text moves to the analysis' ⋯ menu (*Show the log as text*, *Download the log*). **Recommended: yes.**
4. **Which views are in release 1.** **Recommended: Over time, This stretch, Scatter with the histograms, Dithers** (slices 1 to 4 below); Periodic error next (it needs the calibration in the log first).
5. **Settling left out by default**, one switch for every view and every number. **Recommended: yes.**
6. **Whether the findings ship, and with which rules.** **Recommended: ship them in release 1 with five rules** whose evidence is plainest (polar alignment, RA corrects too hard, the star faded or lost, a dither did not settle, seeing-limited); the other eight after a few real logs. A Warn finding also writes one line in the story (yes / no).
7. **Where the numbers are computed.** In Rust on the server (the PHD2 reader is Rust already; the UI, the API for agents and the tests get the same numbers: the design's E.4 question 7), or in the browser. **Recommended: Rust, on the server.**
8. **A PHD2 log from another program** (page 7): parsed on the server and never stored (as drawn), parsed in the browser (a second reader to keep), or not in release 1. **Recommended: on the server, never stored, in a later slice.**
9. **The worm period** on the periodogram: peaks only (no period drawn), a period the person marks per mount, or a built-in table of mount models with sourced values. **Recommended: peaks only at first, then a period marked by hand; a table only with a source per value.**
10. **What the guide log must gain** (the "missing" column): the calibration in force, the algorithms and their parameters, the longest pulses and the Dec mode at each `Guiding Begins`; the settle rule; flip, pause, resume and parameter-change lines; all as PHD2's own lines so PHD2 Log Viewer still reads the file. **HFD per frame** has no PHD2 column: leave it out (the star row shows SNR only) until it is checked whether PHD2 Log Viewer accepts an extra column (the open item "Open a star guider log in PHD2 Log Viewer" of the hardware checklist). **Recommended: the PHD2 lines now, HFD after that check.**
11. **The phone**: one reduced read-only view of a stretch from More › Logs (RMS, one plot, the findings as text). **Recommended: yes.**
12. **Units**: arcseconds by default with a ″ | px switch for the whole page (pixels when the guide optics are unknown). **Recommended: yes.**

## Build order (slices; each a pull request that compares its built screen with these shots at 1180 x 820 and lists every difference)

0. **The log gains its lines** (decision 10): `guidelog.rs` and `star_log.rs` write the calibration in force, the algorithms, the longest pulses, the Dec mode, the settle rule, flip, pause, resume and parameter changes; the PHD2 reader reads them back (round-trip test).
1. **Server analysis, Over time**: `GET /api/guide/logs`, `GET /api/guide/log/analysis` for `view=time` (stretches, RMS with settling left out, decimated series, events), fixture logs in `crates/tracking/tests`, OpenAPI updated.
2. **Web: the entries and Over time**: the Guiding lane's tap and pop-over, the event card's button, the Guiding card's link, the folded timeline with the bracket, the Over time view, This stretch and its switch, zoom, the live stretch (re-read while the log grows). `panels.md` row `ds.guide_log` built; `docs/guide/` updated; tour step or glossary term for *stretch* and *settling*.
3. **Scatter with the histograms, and Dithers** (server views `scatter`, `dithers`; the web views).
4. **What happened here**: the rules engine in the tracking crate with its first five rules, a fixture log per rule that must give its finding, the keys in `messages.en.json` (en, es, fr), the story lines.
5. **Periodic error**: undo the RA corrections, a Lomb-Scargle periodogram, *Mark a period…* (decision 9).
6. **Another log**: the `POST` route on the PHD2 reader, the sheet, the *theirs* label everywhere, the views greyed with their reasons.
7. **The phone's reduced view**, and the other eight rules once real logs have tuned them.

## What was checked, and what was not

- `node check.mjs <web/>` (this folder) walks every frame in both themes: no text under 12 px in the new parts, nothing outside its card or its frame, text contrast 4.5:1 or more against its ground in the night theme. It passes. It reports apart what belongs to the approved language and is not changed here: the rail's and the phone bar's labels and the badges (10.5 to 11.5 px, the approved chrome), and **the red theme's dim ink `#e00000` (4.1:1) and greyed ink `#c00000` (3.2:1) on its grounds**, which are DESIGN.md's palette, used by every approved page: a question for the owner apart from this design, if 4.5:1 is wanted in red too.
- Rendered in headless Chromium (the repository's Playwright) only; not on a real iPad, phone or Pi. No real guide log was analysed: the series are synthetic, so the look of a real night (density, spikes) may differ.
- The rules' thresholds are unmeasured starting points. Whether our PHD2-format log opens in PHD2 Log Viewer is still unchecked (hardware checklist).

## Files

`gen.py` writes the pages (`python3 -I gen.py`), `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`), `check.mjs` runs the checks above (same arguments), `shots.txt` lists the pages and their frames.
