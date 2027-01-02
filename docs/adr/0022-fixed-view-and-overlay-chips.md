# 22. A fixed view: the page never scrolls, messages sit on the picture

Date: 2026-11-27. Status: accepted (covered by the phone and desktop browser tests, which run on the simulators; not yet judged in sunlight on the phone).

## Context

Early versions let the whole page scroll. On a phone the live picture, the Start button and the warnings moved off the screen as soon as a panel grew, a warning appearing moved every control under it, and in sunlight the person at the telescope could not find Stop. Rounds of UI review in 0.7.0 and 0.8.1 to 0.8.2 turned the fixes into a rule.

## Decision

1. **The page does not scroll.** The header (Files, theme, Hide controls), the picture, the tab bar and one status line at the bottom have fixed places; only the controls of the selected tab scroll, inside their own panel.
2. **The picture's size does not depend on what is shown.** Its height is a share of the screen, set per tab, and does not change when a warning, a note or the Start strip comes or goes.
3. **Messages that come and go sit on the picture, taking no height:** warnings that matter (clipping, no target, mount parked, calibrating) are their own chips, everything else worth knowing (a target not found yet, a mount clock that differs, what the last recording saved, the *Set up N of 5* steps) is folded into one notes chip that leads with its key words and is as serious as its most serious note. The status bar at the bottom is one reserved line (tap to read all of it, *Dismiss* to remove); the software version sits at its right edge.
4. **Picture tools are named in words** in one *Tools* sheet on the picture (zoom, prominence view, stretch, overlays, widgets, display), and a tool that does not apply is greyed with its reason, as in [ADR 0021](0021-use-profiles.md).
5. **Start and Stop are always reachable:** the Start strip (Start, Snap, and one line saying what the recording keeps) is under the picture on every tab while the camera is open and idle; during a recording a Stop stays on screen even with the controls hidden (*Hide controls*, *Show controls*).

## Alternatives considered

- A scrolling page with sticky parts: in narrow landscape the sticky header covered the tab bar (fixed in 0.8.2), and the picture still changed size.

## Consequences

- Layout is a constraint on every new control: it must fit the panel, say why it is greyed, and put anything that comes and goes on the picture as a chip, not above or below it.
- The Playwright tests (`web/e2e/round2.spec.ts`, `round3.spec.ts`) check the sizes and the clipping at several phone and desktop viewports, with a wide font as well; changing the layout means changing them.
- The manual screenshots in `docs/img/manual/` predate this layout and were not regenerated.

## Addendum 2026-12-29: one picture size on every portrait phone tab

Point 2 said the picture's height is "a share of the screen, set per tab". Measured on a 390 x 844 phone it was 330 x 248 on Camera and Aim, 268 x 201 on Track, 245 x 184 on Focus and 200 x 150 on Record, and its left edge moved 59 to 124 px between tabs (see [the landscape phone study](../project/landscape-phone-study-2026-12-29.md), section 1). The owner decided (2026-12-29) that the picture keeps **one size and place on every tab**. On a phone in portrait `--pic-h` is `min(36dvh, 75vw)` for all tabs (the Camera tab's old size); a tab whose controls need more room than that leaves scrolls inside its own panel, never the page. Tablets, desktop and the phone landscape layout are unchanged by this addendum. `web/e2e/round3.spec.ts` pins the picture's box on all six tabs.

## Addendum 2026-12-29 (second): the phone held on its side

The owner decided (2026-12-29) that phones are **not** locked to landscape (the web app has no orientation lock and its manifest stays `"any"`; an opt-in lock is for the native apps) and that, held on its side, a phone gives the picture the whole height. On a phone in landscape (a screen at most 520 px tall and wider than tall; tablets and desktop never match) the picture is one size and place on every tab and in every state of the strip: the rail (52 px) is at its left, the vitals strip lies over its foot (translucent, no height taken from it), the chips are on its top left, the tab panel is a 296 px column at the right with the six tab icons on top, and the Start strip, the recording bar or, while the mount moves, STOP at the column's foot. The header's buttons share a foot row with the status line under the picture; there is no wordmark. The foot row has one fixed height, so a recording starting or a message never changes the picture; an answer that needs more room (Stop? Keep or Stop) grows upward over the panel's foot. Everything is inside `env(safe-area-inset-*)`. While a recording runs and the mount moves, STOP stands above the recording bar, so the recording's Stop stays reachable. `web/e2e/round3.spec.ts` pins the picture's box on all six tabs at 844 x 390 and 932 x 430, idle and recording, and the place of STOP.
