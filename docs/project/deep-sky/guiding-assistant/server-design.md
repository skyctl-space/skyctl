# Guiding Assistant and Dec corrections: server design note (2026-12-23)

What the screens in this folder need from the server, written before any of it was built. Tested on hardware: nothing; every claim about a real mount is marked.

### What exists

* `starguide::GuideParams { ra, dec: AxisParams { aggression, hysteresis, min_move_px, max_move_px, resist_switch, fast_switch_px }, dec_mode: DecMode { Both, NorthOnly, SouthOnly, Off }, max_pulse_ms: 2500, min_pulse_ms: 20 }`.
* **Every guider is started with `GuideParams::default()`** (`engine/star_guide.rs` lines 183 and 254): nothing can set the min move, the aggression or the Dec mode today, and there is no route for it. There is **no backlash compensation** in the corrector. The calibration already clears Dec backlash before its Dec leg (G6).
* `guidesamples` keeps the recent samples; `guidelog` writes a PHD2-format log. The guide camera's exposure, gain and optics are `PUT /api/guide-camera/settings`.

### Guiding corrections (a setting of the guide camera on the mount)

Stored with the calibration's key (guide camera identity, its optics and binning, the mount), like `star_calstore.rs`, and read when the guider starts:

```jsonc
{ "dec_mode": "north_only",        // both | north_only | south_only | off   (sky directions)
  "backlash_ms": 0, "backlash_adjust": true,   // added to the first Dec pulse after a reversal; adaptive floor and ceiling
  "min_move_px": { "ra": 0.30, "dec": 0.30 },
  "aggression": 0.70,
  "advanced": { "ra_hysteresis": 0.10, "dec_resist_switch": true, "max_move_px": 5.0 } }
```

* `GET /api/guide/settings` (read), `PUT /api/guide/settings` (settings; applied to a running guider at its next frame, never mid-pulse).
* **Backlash compensation** in `starguide.rs` (pure): remember the last Dec direction; on a reversal add `backlash_ms` to the pulse (capped by `max_pulse_ms`); with `backlash_adjust`, watch the next frames for overshoot (the error changes sign past the min move) or undershoot (no movement) and move the amount between a floor and a ceiling (PHD2's published behaviour; no PHD2 code copied). Greyed in one-way modes.
* **Dec mode in sky directions**: the calibration turned over at the flip (ADR 0037) keeps north as north, so the mode is not flipped by hand. Unverified on a real mount: a hardware-checklist item (some mounts reverse Dec after a flip; ADR 0037 says the AM3's flags do not tell the side).
* A **drift watcher**: in a one-way mode, a Dec error that keeps growing the other way for 5 minutes gives one status-bar line ("Dec drifts south now: North only cannot correct it") and an event; it never changes the mode itself.

### The Guiding Assistant (engine)

* `POST /api/guide/assistant` `{ "seconds": 180, "backlash": true }`: tag **moves** when `backlash` is true (the backlash test pulses Dec), otherwise **session**. `POST /api/guide/assistant/stop` (session). `GET /api/guide/assistant` (read): the live phase and numbers, and the last three results.
* Refusals: no guider running or not calibrated for this side; a run that is exposing (the client pauses the run at the end of its frame first; question 3); polar alignment, autofocus or a Go to running; parked or not tracking.
* **Measure**: the guider keeps finding the star every frame but **sends no pulses**. From the samples: the fast star motion (RMS of frame-to-frame differences, PHD2's "high-frequency star motion"), the RA and Dec drift rates (linear fit), the RA peak to peak and the largest RA rate, the polar alignment error from the Dec drift and the declination. 2 to 10 minutes; 10 sees the periodic error.
* **Backlash**: Dec pulses north until the star moves steadily (clearing), then N equal steps north for at least 16 s in all, then the same steps south; the backlash is the south time that did not move the star, corrected for the measured Dec drift. Every pulse is cut to `MAX_PULSE_CHUNK` (2.5 s: the AM3 family stops a guide pulse after 3 s, `guiding.rs`) and confirmed (the AM3 stuck-pulse rule of 2026-12-15 stays). No result when the south rate is under 90 % of the north rate (binding or balance), said in words. At the end the star is brought back near where it started, and guiding resumes only if it was running before.
* **Recommendations** (server side, so the screen only draws): min move from the fast star motion and the guide scale; guide exposure kept unless the star's SNR is low; backlash compensation from 0.1 s up to 3 s; **one-way Dec above 3 s**, in the direction the drift pushes (PHD2's thresholds); polar alignment suggested when the polar error passes a few arcminutes for the plan's longest exposure. *Apply* writes `PUT /api/guide/settings`.
* Events: `guide_assistant_started`, `guide_assistant_measured`, `guide_assistant_backlash`, `guide_assistant_done`, `guide_assistant_failed`; the numbers go into the guide log as a comment block.
* **Stop motion** ends it at once (it is a guide-pulse sequence, owned by the engine like the calibration).

### What moves the mount

| Step | Moves? |
|---|---|
| Measure | no: tracking only, no pulses |
| Backlash test | **yes**: Dec guide pulses, about 3' north and back; tag `moves`; Stop motion ends it |
| Apply | no: settings only |
| Backlash compensation and Dec mode while guiding | the guider's own pulses, as today |

### Simulator and tests

`simguide` gains a polar error (a Dec drift), a Dec backlash in milliseconds and seeing: the Assistant must recover each within a tolerance (closed-loop tests wait for conditions, never times). The compensation is tested on the simulated backlash: with it, the Dec RMS after reversals drops; in one-way mode no opposite pulse is ever sent. Real AM5: a `hardware-verification` item (measure, apply, one night).
