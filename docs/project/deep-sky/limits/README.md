# Deep sky limits: the horizon as a picture, Moon and altitude limits, the stars-grew notice (approved 2026-12-23)

The owner chose, for the sequencer, **Moon and horizon limits** and **a notification instead of an autofocus when the star size grows**. These mockups place them in the approved language, where they belong, before anything is built. The server side is all off by default: `PUT /api/horizon` (up to 72 points, one per box), a target's `max_alt_deg`, `moon_max_illumination_pct` (judged while the Moon is up), `moon_down_only`, and the plan rules `hfr_alert`, `hfr_rise_pct` (40) and `hfr_rise_frames` (5).

Static, self-contained HTML; iPad landscape 1180 x 820 and laptop 1440 x 900; the phone shows status only. Built on the approved pages (`deep-sky/visual/lib.py`, the sequencer and planning helpers of 2026-12-23, read from main by `gen.py`); nothing new in colour, type or shape. Open `index.html`; pictures in `shots/` (`-red` for the strict red theme). A dashed ember outline (button at the foot) marks what is new. **The site (45° N, 10° E), the horizon (a garden with trees in the east and a house in the south-west) and every time are invented.**

## The idea

**The horizon is drawn, not typed.** Like Equipment draws the rig and Logs draws the night, Settings > Site and clock shows a **panorama of what you see from the telescope**: all around you from north to north, altitude going up, your trees and roof as a dark outline under a line of points you drag. **Tonight's targets are drawn on it**, solid where you will see them and dashed where the ground hides them. A sentence under it says what your change does tonight ("Rosette goes behind the roof at 03:08, 39 min early"). A stretch has a name (*trees*, *roof*) that every later message uses.

**Targets and Night only show the effect**, with one new mark (vertical stripes, "behind your horizon"), the stretch's name in words, the ground drawn under each target's altitude curve, a dashed gap on the night strip, and a Waiting reason in the run bar. Nothing edits the horizon except Settings.

**The Moon is one choice per target**, not three loose fields: *Does not matter*, *Far enough* (at least N° away, at most N % lit, judged while the Moon is up), or *Only when down*. **Highest** sits beside Lowest. The effect is drawn: the Moon on the curve and, for *Only when down*, a chart of the next seven nights ("not tonight; Saturday has 2 h").

**Stars grew is a LOOK, not an action**: the HFR chip turns amber, Sky and focus draws the best of the step, the +40 % line and where it was crossed, gives the likely cause from what the box already measures (star count, temperature, guiding), and offers *Autofocus after this frame* or *Not now*. One amber line in the status bar; a push to the phone; **the run bar does not change** (the run is fine). Set in Night > All night, one new line *Stars*.

## Pages

| Page | What it shows |
|---|---|
| `01-horizon` | Settings > Site and clock with the horizon as a small picture; the horizon editor (the whole dialog, a point selected, the targets on it); laptop: a point dragged to where the telescope points, the effect said live. Red theme for the first two. |
| `02-horizon-effect` | Targets (List) with the hidden hours marked and said, the object card's curve with the ground under it; Night with Rosette ending at the roof; laptop Targets; the run bar's three new reasons. |
| `03-moon-altitude` | Night, target Advanced: *Only when down* on an LRGB galaxy (not tonight, the next nights drawn); *Far enough* on Rosette (40° away, any phase, the wait drawn on the strip and the curve). |
| `04-star-size` | Monitor while running (chip, Sky and focus, filmstrip, status bar); Night > All night with the *Stars* line; the phone: Glance and a push over Alerts. |

## Rules kept

One place per setting (the horizon in Settings, a box-level thing, ADR 0056; Moon and altitude in the target's Advanced on Night, the only editor; Stars in All night because it is the same for every target). Nothing moves the mount from a setting (*Put it where the telescope points* only reads the mount; ADR 0070). One state said once (the run bar keeps Running during a LOOK). The word beside the colour (stripes for the horizon, diagonal hatch for the Moon, a word in each row). One primary per region. The server judges (the Check and the run read the same horizon; one estimator). The Advanced fold of a target: 16 controls with *Far enough* (the approved 14, plus Highest and the Moon choice), which is the limit of rule 7 for one fold; *Only when down* has 14.

## The owner's answers (2026-12-23: "Approved, build it")

1. **The horizon lives in Settings > Site and clock.**
2. **A new target takes its Moon rule from its preset**: broadband (L, RGB, LRGB, OSC) *Only when down*; narrowband (Ha, OIII, SII and their mixes) *Far enough, 40°*; changed afterwards in the target's Advanced.
3. ***Autofocus after this frame* is offered**, on the iPad and laptop only, never on the phone; and a new plan starts with *Stars* on at 40 % for 5 frames.

## Not checked

A real iPad or Safari; long translations; the Targets Sky view with the horizon as the map's ground (described in page 02, not drawn); the List view of the horizon points and the import preview (described, not drawn). The target paths are worked out for the invented site with a simple formula, good to a degree, enough for a picture.

## Files

`gen.py` writes the pages (`python3 gen.py`; it reads `planning/gen.py`, `sequencer/gen.py` and `visual/lib.py` in the folder above), `sky.py` is the invented site, horizon and target paths, `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`).
