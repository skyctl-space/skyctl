# The image world at stage 4: a minimum move on Auto against the old 0.15 px

Five seeds (1 to 5) of 600 s after a 60 s start, a dither of 3 px at 60 % of the run, PHD2's simulator defaults, the scenarios of `simguide::phd2_scenarios` at 1.2, 2.5 ("default") and 4 arc seconds a pixel; the table is the mean of the five. Auto is PHD2's smart default `max(0.1515 + 0.1548 / scale, 0.15)` on both axes, the other column is the fixed 0.15 px both axes had before stage 4. Made by `PHD2_BASELINE_OUT=<file> cargo test --release -p skyctl-tracking --test phd2_closed_loop image_world_auto_min_move -- --ignored --nocapture`; the test fails if Auto is more than 3 % worse on total RMS at any of the three (the plan's acceptance). Tested on simulators only. Auto sends fewer pulses (it waits for a larger error) for a total RMS a little higher, inside the 3 % the plan allows.

| scenario | scale "/px | Auto min move px | 0.15 px total RMS " | Auto total RMS " | change | 0.15 px RA / Dec " | Auto RA / Dec " | 0.15 px pulses/min | Auto pulses/min |
|---|---|---|---|---|---|---|---|---|---|
| default | 2.5 | 0.213 | 1.475 | 1.503 | +1.9 % | 1.01 / 1.02 | 1.01 / 1.07 | 35.2 | 29.5 |
| scale-1.2 | 1.2 | 0.280 | 1.372 | 1.396 | +1.7 % | 0.91 / 0.95 | 0.92 / 0.99 | 44.0 | 37.8 |
| scale-4 | 4 | 0.190 | 1.617 | 1.627 | +0.7 % | 1.16 / 1.09 | 1.18 / 1.08 | 26.7 | 21.6 |
