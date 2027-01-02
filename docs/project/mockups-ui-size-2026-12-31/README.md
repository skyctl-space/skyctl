# Interface size: mockups (2026-12-31)

**Proposed, not approved.** The proposal, with the audit, the decisions and the tests, is [proposal-interface-size.md](../proposal-interface-size.md).

The `m` boards show the **built app on the simulators**, with today's size on the left (Gloves). Standard and Compact are the same app with a **prototype stylesheet injected**: `src/standard.css`, `src/compact-touch.css` (Compact on a touch screen), `src/compact.css` (Compact with a mouse). That stylesheet overrides only sizes, so a picture shows what the tokens would do, not finished styling. The deep-sky board uses the density that is already built (`gloves`, `touch`, `fine`). The `p` boards are drawn HTML in the tokens of [DESIGN.md](../../../DESIGN.md). Night theme. A dashed cyan outline marks what is new.

| Board | What it shows |
|---|---|
| [m01](m01-phone-solar-camera.png) | Solar, Camera tab, phone 390 x 844. Standard and Compact draw 36 and 34 px inside the 44 px hits: the Gain row comes into view without scrolling the panel. The picture slot is fixed on a phone (ADR 0022), so the panel gains rows, not the picture. |
| [m02](m02-phone-solar-aim.png) | Solar, Aim tab, phone 390 x 844 |
| [m03](m03-laptop-solar-aim.png) | Solar, Aim tab, laptop 1440 x 900 (a mouse): the biggest difference. All 12 rail items fit without the scroll arrow, the panel shows about 40 % more, and the picture grows a little. At a 56 px rail the labels are cut ("Promi…"), so the rail keeps 72 px on a wide screen. |
| [m04](m04-ipad-deepsky-monitor.png) | Deep sky, Monitor, iPad 1180 x 820: the existing `gloves`, `touch` and `fine` densities, which become Gloves, Standard and Compact |
| [p01 phone](p01-picker-phone.png), [p01 desktop](p01-picker-desktop.png) | Setup wizard, step 2 *Size of the controls*: Automatic preselected, live preview, saved on this device only |
| [p02](p02-settings-display.png) | Settings > Display (scope *This device*, in the Access group): the four-way choice, the preview, the optional *Gloves at night* |

Not drawn: the red and day themes (only tokens change), phone landscape, the 320 px phone, and the hit pads (they are invisible; the spec checks them).

Regenerate:

1. Start a release server on the simulators, solar on port 18431 and deep sky (`SKYCTL_DEEPSKY=1`) on 18432, both serving `web/dist`.
2. Copy `src/shots.mjs` into a checkout's `web/` (so that Playwright resolves) and run `node shots.mjs <out> <this folder>/src`. The `m` boards are then three shots side by side with a label.
3. `python3 src/gen.py`, then `src/render.mjs` the same way (`node render.mjs <this folder>/src`), draws the `p` boards.

`shots.mjs` replaces any `*.local` host name in the page with `skyctl.local`.
