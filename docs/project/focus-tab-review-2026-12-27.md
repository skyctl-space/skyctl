# The Focus tab: review and proposal (2026-12-27)

Status: **proposal for the owner**. Nothing here is built. Screens of today are from the simulators (release 1.0.0-beta2 code, `main` at eb26360d), at an iPhone portrait viewport (390 x 844) and a desktop (1440 x 900). The numbers of the real Sun session are the owner's, from the session of 2026-12-27 (Lunt with a 3x Barlow, ZWO EAF).

Read with: [ADR 0025](../adr/0025-focuser-and-the-focus-tab.md) (the focuser, the Focus tab, autofocus), [ADR 0022](../adr/0022-fixed-view-and-overlay-chips.md) (fixed screen), [ADR 0078](../adr/0078-tabs-lead-with-operational-controls-what-the-record-tab-and-the-status-bar-say-during-a-recording.md) (tabs lead with operational controls), [DESIGN.md](../../DESIGN.md), [design/solar.md](design/solar.md), [ui-guidelines.md](ui-guidelines.md).

Mockups: [mockups-focus-2026-12-27/](mockups-focus-2026-12-27/) (PNG, with the generator in `src/`). Screens of today: [mockups-focus-2026-12-27/today/](mockups-focus-2026-12-27/today/).

## In one paragraph

The Focus tab is one long column of everything the focuser can do: about **1,740 px of content in a 411 px panel on the phone (four screens)**, with **Start autofocus two and a half screens down**, below a ten-line help paragraph. The Sun autofocus is one coarse sweep, and its finer pass is a **second button that appears only after the first ends**; the star autofocus does the same thing with a switch. There is no "refocus": the only careful run (measure first, keep only if better, else go back) is hidden inside the meridian flip, and it sweeps ±200 steps in 67-step jumps to correct a drift of 5 steps. Two behaviours are worse than confusing: **a failed or stopped Sun autofocus leaves the focuser where the sweep was** (400 steps out of focus in the run below), and **an autofocus started after the Sun moved scores nothing for 90 s and then blames the cap and the exposure**. The proposal: two actions, **Find focus** (wide, then fine by itself) and **Refocus** (a very fine pass around here that keeps only a better place, the same run as Focus after the flip); progress and results at the top of the tab, on a chip and in the status bar; everything set once in a closed **Setup** group; and, as a proposal, **Refocus every N minutes** as a row of the recording plan.

## What confuses today

| Screen | What it shows |
|---|---|
| ![phone, top](mockups-focus-2026-12-27/today/t01-phone-idle-top.png) | Phone, idle, the first screenful. The focuser's position is said twice (the row's summary and the big number) and a third time further down (the device card) and a fourth (the Go to box's placeholder). The pad is fine. No sign of autofocus. |
| ![phone, score](mockups-focus-2026-12-27/today/t02-phone-idle-score.png) | One scroll down: the score is said a third time (the picture widget, the row summary, the big number), then a ten-line help paragraph in the middle of the controls, then a warning ("press Reset history") that is a chore the app could do. |
| ![phone, autofocus](mockups-focus-2026-12-27/today/t03-phone-idle-autofocus.png) | Two and a half screens down: Start autofocus, its range, a paragraph, the saved position (greyed, its reason a paragraph above), Go to position, then Focuser settings. |
| ![phone, sweep](mockups-focus-2026-12-27/today/t04-phone-sweep.png) | During the sweep, scrolled: the chosen range is greyed in dark ink on a dark fill and cannot be read; the progress is under the Stop button; the status bar still says **Ready to record**. |
| ![desktop, sweep](mockups-focus-2026-12-27/today/t05-desktop-sweep.png) | Desktop during a sweep: the top of the tab and the status bar say nothing about it; the focus assist says **Sharper** while the sweep moves the focuser away from focus (its verdict compares bursts of different positions). |
| ![desktop, result](mockups-focus-2026-12-27/today/t06-desktop-result.png) | The result: "Autofocus done", a curve with no positions on its axis, a sentence that does not say where it started or how far it moved, then **Finer pass: ±100 around here, more averaging**, a second click. Save position is below, greyed. |
| ![phone, failed](mockups-focus-2026-12-27/today/t07-phone-failed.png) | The failure reproduced: the Sun had drifted since the score was switched on; the sweep waited 90 s at its first point and failed with "is the target in view, the cap off, the exposure right?". The focuser stayed at **3600**, 400 steps from where it started (the Go to box shows it). |
| ![phone, stars](mockups-focus-2026-12-27/today/t08-phone-stars-finer-switch.png) | The Other profile: the same range buttons, and the finer pass is a **switch** here (on by default). A chip ("No target found yet") lies over the vitals strip. |
| ![deep sky](mockups-focus-2026-12-27/today/t09-deepsky-equipment-focuser.png) | The deep-sky Equipment inspector for comparison: position, four move buttons, **Last autofocus**, one **Autofocus** button, the rest folded under Advanced. This is close to what the solar tab should be. |

## Problems, by priority

**P0** loses focus or data without saying so; **P1** makes the task slow or wrong; **P2** confusing; **P3** polish.

| # | Problem | Where | Evidence |
|---|---|---|---|
| **P0-1** | **A failed or stopped Sun autofocus leaves the focuser where the sweep was**, up to the full range from focus. Only the flip's run goes back (`back = may_move && a.gate.is_some()`); Stop says "Stopped; the focuser stays where it is". A person who presses Stop because something looks wrong ends up out of focus. | `engine/focus.rs` `step_autofocus` (fail path), `engine/cmd_devices.rs` `cmd_autofocus_stop` | t07: started at 4000, failed at 3600 |
| **P1-1** | **An autofocus started after the Sun moved scores nothing for 90 s and then blames the cap, the target and the exposure.** The person's sweep reuses the focus assist's scoring window when the assist is already on; the flip's run makes a fresh one. The warning "press Reset history" says what to do, but the autofocus failure does not. | `cmd_autofocus_start` (`if self.focus.state.is_none()`), compare `start_flip_autofocus` | reproduced on the simulator, t07 |
| **P1-2** | **The fine pass is a second click** (Sun) or a switch (stars). The Sun's appears only after the coarse sweep ends and is easy to miss; the owner wants it automatic, as on ASIAIR. | `FocuserPanel.tsx` (Finer pass button; `then_finer` switch) | t06, t08 |
| **P1-3** | **There is no refocus.** The careful run (measure here, sweep, check, keep only if no worse, else go back) exists only after a flip, and sweeps ±200 steps in 7 points (67-step spacing, 3 bursts) to correct drifts of a few steps; the person's sweep has no check at all and moves to whatever the parabola says. | `FLIP_AF_SPAN` 200, `FLIP_AF_POINTS` 7; `cmd_autofocus_start` has no gate | today's flip refocus moved 5 steps |
| **P1-4** | **The tab is four screens tall on a phone**; the action is 2.5 screens down, under a ten-line paragraph. ADR 0078 says a tab leads with its operational controls and puts set-once things in a closed Setup group; here autofocus, the saved position, Go to, the settings and Disconnect are all open. | `FocusTab.tsx`, `FocuserPanel.tsx` | tab panel `scrollHeight` 1739 px, `clientHeight` 411 px (phone); 1712 / 750 (desktop) |
| **P2-1** | **The state is not where you look.** During a sweep the status bar says "Ready to record", there is no chip, the tab mark does not change, the progress sits under Stop at the bottom; the focus assist keeps saying Sharper / Softer from bursts taken at different positions. | `StatusBar` / `messages.ts`, `chipsFor`, `FocusAssist.tsx` | t04, t05 |
| **P2-2** | **The same fact several times**: the position four times, the score three times. | `FocusTab.tsx` (Disclosure summaries), `DeviceCard`, Go to placeholder | t01, t02 |
| **P2-3** | **Names do not line up.** "Start autofocus", "Finer pass: ±100 around here, more averaging", "Then a finer pass", "Focus after the flip", "Autofocus kept the starting position": the person never sees one word for "find focus" and one for "touch it up", and cannot tell that Focus after the flip is a refocus. | i18n `focuserpanel.*`, `meridianflip.focus_after_flip*` | |
| **P2-4** | **The result says too little where it is read**: no start position, no distance moved, no score before and after, no positions on the curve's axis, no Undo; Save position is below and greyed with its reason in a paragraph elsewhere. | `AutofocusResult` | t06 |
| **P2-5** | **Text that is not translated or not text**: the engine's autofocus messages are English strings built in Rust (`analyse_sweep`, "Point N of M", the failure reasons), not keys (ADR 0053); in the web, the curve's `aria-label` is a literal ("Sharpness score at ... focuser positions"), the result's CSS class name comes from the catalogue (`className={t('focuserpanel.af_result_af_state', ...)}`: a translation would break the styling) and "saved" is a literal. | `engine/focus.rs`, `FocuserPanel.tsx` | |
| **P3-1** | A greyed segmented control's chosen segment is unreadable (dark ink on the light "chosen" fill). | `Segmented` disabled style | t04 |
| **P3-2** | On the phone a picture chip ("No target found yet") lies over the vitals strip. | `chipsFor` placement | t08 |
| **P3-3** | Star size on the Sun profile is a greyed row that says "needs the Other profile" (and there is a Deep sky profile now): right by ADR 0021, but its wording is out of date. | `focustab.star_size_needs_stars` | t02 |
| **P3-4** | "Reset history" is a chore: the scoring window could follow the one Sun model (`sunmodel.rs`) instead of staying where the Sun was when the score was switched on. | `focus` scoring window | t02 |

## What today's real numbers say about the ranges

The owner's session (Lunt, 3x Barlow, ZWO EAF), a ±200-step sweep of 7 points:

| Distance from the peak | Score | Share of the peak |
|---|---|---|
| 0 | 1.14 | 100 % |
| ±67 | 0.77 to 0.86 | about 70 % |
| ±200 | about 0.66 | about 58 % (close to the floor) |

A bell through those points has a width (1/e above the floor) of about **67 steps**: the score falls to about 75 % at roughly ±60 steps and is on the floor beyond about ±130. Three things follow.

1. **A parabola only fits near the top.** Points beyond about ±130 steps are on the floor and add time, not information. A sweep that has to *find* focus needs width; one that has to *refine* it needs its points on the slope, within about ±70.
2. **A refocus is a different job.** The flip refocus moved 5 steps. With ±200 in 7 points only the middle three points (at -67, 0, +67) are on the peak; the fit is then made from three points 67 steps apart to find a change of 5. A pass of **±60 in 7 points (20-step spacing)** keeps every point on the slope (about 75 % of the peak at the ends) and gives the fit seven points instead of three.
3. **A few steps is at the noise floor.** Between the peak and ±20 steps the bell drops by about 0.04, close to one point's error (±0.03 to 0.04 in today's screens). So a refocus cannot prove a 5-step change from one sweep: averaging more bursts per point (4 instead of 2 or 3) and the existing check (measure again at the new place, keep only if no worse) matter more than the exact peak.

**Recommended defaults** (the owner decides, below):

| Run | Range | Points (spacing) | Bursts per point | Check | Time, about |
|---|---|---|---|---|---|
| **Find focus**, wide pass | ±400 | 9 (100) | 2 | none | 1 min |
| **Find focus**, fine pass, by itself, centred on the wide pass's result | ±100 | 9 (25) | 3 | measure again at the result | 1.5 min |
| **Refocus** (button, after a flip, every N minutes) | ±60, or the width learned by the last Find focus (see below) | 7 (20) | 4 | measure here first; measure again at the result; keep only if no worse, else go back | 2 min |

Times assume about 1 s to move, 1.2 s to settle (`AF_SETTLE`) and a 2.5 s burst. The refocus range can be **learned instead of guessed**: every Find focus measures the bell's width; the refocus range is that width (where the score falls to 75 %), clamped to 30 to 200 steps and kept per optical setup. Today it would be ±60. With another telescope, a different gear ratio or another focuser, the steps mean something else, so a fixed ±60 would be wrong there; the learned width is not.

**Should the person see the range and points?** Not on the tab. Points and bursts are server defaults, kept in the API for an agent or an experiment; the ranges are one closed row under Setup (mockup E), with the learned refocus range written as a suggestion.

## The proposed flow

**One tab, top to bottom (phone, mockup A):**

1. **One line of truth:** the position, the temperature, and a badge: NOT FOCUSED TODAY, IN FOCUS 14:02, FOCUSING, or a warning. The position is said here only.
2. **The pad** in one row: − step, the step size, + step, Stop (the same component as the rail's Focus card, decided exception of 2026-12-12).
3. **The score** in one line: the number, its error, "Sharper / Softer" (paused during an autofocus), a small history. The help paragraph goes behind the glossary term (a word with an **i**).
4. **Two actions:** **Find focus** (wide, then fine) and **Refocus** (fine, around here). The primary (ember) is Find focus until focus was found today with this optical setup, then Refocus: it is what you do next.
5. **SETUP**, closed rows: Autofocus (the ranges, Focus after the flip), Saved position (Save, Go to saved, Go to a position), Focuser (maximum, backlash, reverse, beep, set zero, Disconnect, the device facts).

The whole operational part fits in the phone's first screenful; only the Setup rows are below it.

**While it runs (mockup B, desktop H):** the actions are replaced in place by a run block: which pass, a two-part progress (wide, fine), the curve growing with the positions on its axis, **Stop autofocus**, and the sentence "Stop puts the focuser back at 4000, where it started". A chip on the picture (**Autofocus · fine 3/9**) shows it on every tab and opens the Focus tab; the status bar says **Focusing: fine pass, point 3 of 9** instead of "Ready to record"; Start is greyed with its reason.

**After (mockup C, desktop I):** a result block where the decision is made: **Focus found at 4282**, "Moved +282 from 4000. Score 1.14 (was 0.41)", both passes in one curve, **Save for <optical setup>** and **Undo: back to 4000**. The badge turns IN FOCUS with the time.

**Refocus (mockup D):** the same block: "Refocus moved 4277 → 4282 (+5). Score 1.14 at the new place, 1.09 before. Checked twice; kept." or, in doubt, "Refocus kept 4282" with why.

**Failures that say what to do (mockup G):** each says where the focuser is now and the one thing to do, with a button when the app can do it ("Re-centre the window and try again", "Find focus from here").

**Periodic refocus (proposal, mockup F):** a row of the Record tab's plan, **Refocus: every 60 min, between bursts**, off by default. While it runs the recording bar says **Refocusing · point 4 of 7** and the status bar **Refocusing between bursts**; the Focus tab's Setup row shows it read-only. The Meridian flip panel's **Focus after the flip** stays where it is (a shipped feature stays, ADR 0078) and becomes the same Refocus run.

Phone:

![phone flow](mockups-focus-2026-12-27/f01-phone-flow.png)

![refocus, setup, periodic](mockups-focus-2026-12-27/f02-phone-refocus.png)

![messages](mockups-focus-2026-12-27/f03-messages.png)

Desktop:

![desktop running](mockups-focus-2026-12-27/f04-desktop-running.png)

![desktop result](mockups-focus-2026-12-27/f05-desktop-result.png)

The mockups use the tokens of DESIGN.md (night theme): one ember primary per region, state as a word in a badge beside its colour, Stop as the filled danger, greyed controls dashed with their reason. In the red theme the curve's two passes differ by dash and dot (wide pass dashed), not by colour.

## Proposed server behaviour

| # | Change | Where |
|---|---|---|
| S1 | `POST /api/focuser/autofocus` takes `mode`: `find` (default) or `refocus`. **find** runs the wide sweep and then, by itself, a fine sweep centred on the wide result (`span` a quarter of the wide one, 9 points, 3 bursts), then measures once more at the result; one status with `pass` and `passes`, like `status.star_focus`. **refocus** is today's flip run (`AfGate`: baseline, sweep, verify, keep or go back) with the refocus defaults. `span`, `points`, `bursts` stay optional overrides. | `engine/cmd_devices.rs`, `engine/focus.rs`, `api-routes.json`, `docs/reference/api.md` |
| S2 | `start_flip_autofocus` becomes `refocus` mode (its range from S5, else ±100), so "Focus after the flip" and the Refocus button are one run. | `engine/focus.rs`, `engine/flip.rs` |
| S3 | **Every failure and every Stop puts the focuser back where it started** (all modes), and the message says the position. A success can be undone (`POST /api/focuser/autofocus/undo`, or a move to `start`, which the status already carries). | `step_autofocus`, `cmd_autofocus_stop` |
| S4 | **A fresh scoring window at every autofocus start**, placed from the one Sun model (like the flip's run does today; for a planet the existing detection). Better still, the focus assist's window follows the Sun model, and "Reset history" goes. | `cmd_autofocus_start`, the focus scoring window, `sunmodel.rs` (read only) |
| S5 | The status keeps the **last success per optical setup**: time, position, score, and the bell's width (the distance at which the score fell to 75 %, from the fine pass). The badge reads it; the refocus range is that width, clamped 30 to 200. | `status.focuser`, the optical setup file |
| S6 | All autofocus messages become keys (`msg::keyed` / `notice_key`), with parameters, like `star_focus` (`message_key`, `message_params`). | `engine/focus.rs`, `messages.en.json` |
| S7 | During an autofocus the focus assist's Sharper / Softer verdict is paused (`status.focus.note` says why) and its history is cut at the start of the run. | `FocusAssist.tsx`, `status.focus` |
| S8 | **Refocus every N minutes (proposal):** a recording-plan field `refocus_every_min` (off, 30, 60, 90, 120). Between bursts when the wait is long enough for a refocus (about 2 min); for a continuous recording, it pauses and resumes it with the flip's own machinery (`resume_after_flip`, generalised). Never during a burst; skipped (with a notice) when the Sun is not tracked or the sky is cloudy (the baseline score is far below the last success's); each run is an `autofocus_end` event and the position is already in the sidecar notes, so a stack can be traced to it. | `engine/capture.rs`, `engine/flip.rs`, the Record plan |
| S9 | Refocus that peaks at an end of its range extends once on that side (one more range) before it gives up, instead of failing as "at the edge". | `judge_auto_sweep` |

These amend ADR 0025 decision 5 (a sweep, nine points, a return to the peak): a new ADR or an addendum, written when the owner decides.

**For this afternoon's experiment** (hourly fine pass): the flip's run already logs what the evidence needs: `autofocus_baseline` (score where it started), `autofocus_verify` (score at the new place) and `autofocus_end` (`kept_why` when it went back), with the positions. Until S1 exists, the only way to start that run by hand is a flip; a plain `POST /api/focuser/autofocus` with `{span: 60, points: 7, bursts: 4}` gives the sweep and its curve but **no baseline, no check and no go-back** (P0-1 and P1-3), so its result is read from the curve, and the score before it from the focus assist's history.

## Deep sky

The deep-sky Equipment inspector already has one **Autofocus** button and the finer pass on by default (`then_finer`, t09); the solar tab on the Other and Deep sky profiles still shows that pass as a switch with a paragraph (t08). Proposal: drop the switch (the API keeps `then_finer`), call the star run **Find focus** too, and leave a star **Refocus** (a narrow HFR pass with the same keep-or-go-back check) for the deep-sky plan's "autofocus every N frames" to a later proposal.

## Decisions for the owner

Each with the recommended option first.

| # | Decision | Options | Recommended |
|---|---|---|---|
| D1 | One action that does the wide and the fine pass | (a) **Find focus** = wide then fine by itself; the "Finer pass" button goes. (b) Keep the button. (c) A switch, as for stars. | **(a)**, as ASIAIR. |
| D2 | A separate Refocus | (a) **Refocus** button = the flip's careful run with fine defaults; Focus after the flip uses it. (b) Only Find focus, with a smaller range. | **(a)**: a refocus must never make focus worse; finding focus may move far. |
| D3 | The refocus range | (a) **Learned from the last Find focus** (75 % width, 30 to 200, per optical setup), ±100 before there is one. (b) Fixed ±60 / 7 points / 4 bursts. (c) Keep ±200 / 7 / 3. | **(a)**; today's numbers give ±60. |
| D4 | Range, points and bursts on screen | (a) **Ranges only, in Setup › Autofocus**; points and bursts API only. (b) All three in Setup. (c) As today (range on the tab). | **(a)**. |
| D5 | Stop and failures | (a) **Always back to where it started**, said in the message; Undo after a success. (b) Stop leaves it where it is, failures go back. | **(a)**: Stop is pressed when something looks wrong. |
| D6 | A dead band for refocus (move only when the new peak is at least N steps away) | (a) **None for now**: the check (no worse) already protects; look again after the hourly data. (b) 8 steps. | **(a)**. |
| D7 | Periodic refocus | (a) **A row of the Record plan, off by default, every 60 min, between bursts; a continuous recording is paused and resumed as for the flip.** (b) A Focus tab setting. (c) Not now. | **(a)**, after the hourly experiment shows it helps. |
| D8 | Focus after the flip | (a) **Stays a switch in Aim › Meridian flip; the Focus tab's Setup row shows it.** (b) Moves to the Focus tab. | **(a)** (a shipped feature stays where it is). |
| D9 | The score switch ("Show the score") | (a) **The score is on whenever the Focus tab is open or an autofocus runs; the switch goes to Setup.** (b) As today. | (a), if the Pi's CPU allows it (the score scores bursts; to be measured on the Pi 5 during a recording, where it is not needed). |
| D10 | The ten-line help paragraph | (a) **Behind the glossary term on "score"**. (b) As today. | **(a)**. |
| D11 | The scoring window | (a) **Follows the one Sun model; "Reset history" goes.** (b) A fresh window at each autofocus only (S4's minimum). | (a); (b) at least, as part of the P0/P1 fixes. |

### The owner's answers (2026-12-27)

All eleven as recommended: D1 (a), D2 (a), D3 (a), D4 (a), D5 (a), D6 (a), D7 (a, built after the hourly experiment of 2026-12-27 is read), D8 (a), D9 (a, after measuring the score's CPU cost on the Pi during a recording), D10 (a), D11 (a).

## Suggested order of work

1. **Fixes first (P0-1, P1-1, P2-5)**: back to the start on every failure and Stop; a fresh scoring window at each start; keyed messages. Small, no UI decision needed beyond D5.
2. **Server S1, S2, S5, S7** (find with an automatic fine pass, refocus mode, last success per setup).
3. **The tab rebuilt to the mockups** (one pull request; tour anchors `data-tour="focus"`, `"focuser"`, `"starsize"` kept; `docs/guide/` updated; the browser tests' names "Start autofocus" and "Finer pass" change to Find focus and Refocus).
4. **S8 periodic refocus**, after the hourly experiment and D7.

## What was not tested

Simulators only. The timings are estimates from the engine's constants, not measured; the bell width is fitted by eye to four numbers from one session; the simulated telescope's focus curve is not the Lunt's. The flip refocus behaviour was read from the code, not run.
