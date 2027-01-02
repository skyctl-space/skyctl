# Red theme: dim text at 4.5:1, greyed text at 3:1 (owner's decision 2027-01-02)

Before and after screenshots at 1180 x 820, red theme, simulators only: Monitor, Equipment, and Logs with the guide analysis (`*-before.png`, `*-after.png`).

| Token | Before | After | Page `#060000` | Surface `#0e0000` | Button `#160000` | Selected row (8%) on page / surface |
|---|---|---|---|---|---|---|
| `--muted`, `--faint` (dim text) | `#e00000` (4.14 / 4.09 / 4.03) | `#f40000` | 4.81 | 4.76 | 4.69 | 4.64 / 4.55 |
| `--disabled-fg` (greyed text) | `#c00000` | `#c00000` (unchanged, on purpose) | 3.22 | 3.18 | 3.13 | 3.10 / 3.04 |
| `--fg` (text, unchanged) | `#ff0000` | `#ff0000` | 5.21 | 5.16 | 5.08 | 4.85 / 4.76 |

`#f40000` is the lowest red that reaches 4.5:1 on every ground (`#f00000` is 4.42 on a selected row over a surface). `--control-line` and `--track` stay `#c00000` (borders and marks, not text, 3:1 floor).

Owner's decision 2027-01-02, after seeing the numbers: pure red tops out at 5.21:1, so holding greyed text at 4.5:1 made it look like normal text. Dim text stays at 4.5:1; greyed text stays at about 3:1 (the old `#c00000`, the lowest allowed) so that it reads as off, beside its dashed border and the reason under it.

Checked by `web/scripts/check-theme-contrast.mjs` (CI docs job): `DIM_MIN = 4.5` for dim and faint text, `GREYED_MIN = 3.0` for `--disabled-fg`, on every ground, selected rows included.
