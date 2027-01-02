# Red theme: dim and greyed text at 4.5:1 (owner's decision 2027-01-02)

Before and after screenshots at 1180 x 820, red theme, simulators only: Monitor, Equipment, and Logs with the guide analysis (`*-before.png`, `*-after.png`).

| Token | Before | After | Page `#060000` | Surface `#0e0000` | Button `#160000` | Selected row (8%) on page / surface |
|---|---|---|---|---|---|---|
| `--muted`, `--faint` (dim text) | `#e00000` | `#f40000` | 4.14 to 4.81 | 4.09 to 4.76 | 4.03 to 4.69 | 4.64 / 4.55 |
| `--disabled-fg` (greyed text) | `#c00000` (3.22 / 3.18 / 3.13) | `#f40000` | 4.81 | 4.76 | 4.69 | 4.64 / 4.55 |
| `--fg` (text, unchanged) | `#ff0000` | `#ff0000` | 5.21 | 5.16 | 5.08 | 4.85 / 4.76 |

`#f40000` is the lowest red that reaches 4.5:1 on every ground (`#f00000` is 4.42 on a selected row over a surface). `--control-line` and `--track` stay `#c00000` (borders and marks, not text, 3:1 floor).

Pure red tops out at 5.21:1, so at 4.5:1 dim and greyed text are 0.4:1 below normal text and the colours are almost the same. Greyed text is now told apart by what already carried it in red (dashed border, the reason written under it), not by colour. If a stronger cue is wanted, a proposal: italic or a dotted underline for greyed text.

Checked by `web/scripts/check-theme-contrast.mjs` (CI docs job): new `DIM_MIN = 4.5` for these three tokens on every ground, selected rows included.
