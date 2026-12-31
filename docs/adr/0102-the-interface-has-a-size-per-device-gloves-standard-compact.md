# 0102. The interface has a size, per device: Gloves, Standard, Compact

- Status: Accepted
- Date: 2026-12-31

## Context

The solar screen was designed for a gloved hand on a phone in sunlight. On an iPad or a laptop that is about 1.6 to 2 times a native app: 16 px text, 44 px buttons, 52 px tabs where macOS draws 13 px text and 22 to 28 px controls. The audit and the mockups are in [the proposal](../project/proposal-interface-size.md); the owner decided on 2026-12-31.

## Decision

1. **Names:** Gloves, Standard, Compact, and Automatic. One setting for both products: deep sky's `gloves`, `touch` and `fine` densities are the same three.
2. **Per device**, never per box: `localStorage` (`rf-ui-size`), read before the first paint; `data-size` on `<html>` carries the size in force (`web/src/size.ts`, `web/src/size.css`). It is in Settings, Display (Access group, beside Language) and is step 2 of the setup, with a live preview. It is not in the device store (IndexedDB is read after the first paint).
3. **Automatic** is Standard on a touch screen (`any-pointer: coarse`, the phone apps) and Compact with a mouse and in the desktop app. It is the choice of every new device **and of every device that already existed**: after the update a laptop is drawn Compact and a phone Standard, and Gloves is one tap away. Nothing picks Gloves by itself.
4. **Gloves is today's solar screen** (the stylesheet's own numbers) and deep sky's `gloves`. Standard and Compact change tokens: the root font size (every `rem` follows), the drawn height of a control (`--tap`), of a row (`--row`), of a field (`--field`) and of the chrome. The mechanism is tokens, not CSS `zoom`: the picture, the sky map, STOP, Stop motion, the slew pad and the recording bar do not shrink, and the coordinates of the overlays do not change.
5. **A touch screen never has a hit under 44 px.** A control drawn smaller carries an invisible `::before` pad; rows pressed edge to edge, fields and dense rows (tabs, the rail, the status bar, segmented controls, the exposure's fine buttons) are drawn at 44 on touch. Compact on a touch screen is drawn at 36 like Standard (two 34 px buttons 8 px apart cannot each have 44 px).
6. **No text under 12 px at any size**, for everyone: a font size written in `rem` that could fall under 12 px at the smallest root is `max(12px, ...)` (`web/scripts/check-font-floor.mjs`, in the docs job).
7. **The suite is Gloves** (`web/e2e/gloves.ts`, in the Playwright config) and one spec, `web/e2e/ui-size.spec.ts`, checks Standard and Compact on key screens at four viewports with geometric rules; it runs in the full suite and, in the fast gate, when a stylesheet, the shared controls or the size code change.

## Alternatives considered

- CSS `zoom` or a viewport scale: shrinks the picture and the map, changes the overlays' coordinates and cannot keep a 44 px hit while drawing smaller.
- A box setting: the same computer is driven from a gloved phone and from a laptop.
- Existing devices keep Gloves until changed (the proposal's recommendation): the owner chose Automatic for everyone, so that laptops stop looking oversized at once.

## Consequences

- The screen is up to 1.3 times denser on a laptop after the update; release notes say so, with where to go back.
- Every new control uses `--tap`, `--row` or `--field`, never a literal 44 px for a button, and meets `ui-size.spec.ts`.
- `check-font-floor.mjs` refuses a small `rem` size without `max(12px, ...)`.
