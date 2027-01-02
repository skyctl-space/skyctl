# Deep-sky UX rules: violations today

Made by `node web/scripts/check-ui-rules.mjs --write` (warn-only; 1 found). Rules: [ui-guidelines.md](ui-guidelines.md), "Deep-sky UX rules".


## Rule 6 deep-sky words (no Sun, Video/Still or ms in deep sky)

- `deepsky.corr.pulse_why`: 50 to 8000 ms, as PHD2. Over Bluetooth the computer cuts each pulse at 400 ms, and says so when it happens 5 times in a row.
