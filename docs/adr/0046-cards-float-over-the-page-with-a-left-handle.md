# 0046. Cards float over the whole page, with the title and the drag handle on their left edge

- Status: Accepted (simulators and a browser only; not yet looked at on a real phone)
- Date: 2026-12-11
- Extends: [0022](0022-fixed-view-and-overlay-chips.md) (the fixed screen), [0029](0029-rail-and-floating-cards.md) (the rail and the floating cards)
- Issue: [348](https://github.com/ddompe/rustflare/issues/348)

## Context

On a 320 x 556 px phone in portrait the picture is about 110 px high. A card (Focus, Display, Rotator, soon the filter wheel and the flat cover) was kept inside that stage, so it showed a header with a row of buttons and the rest was cut off. The contributor who found it proposed docking the card as a panel in the lower half of the screen, in place of the tab's panel. We decided against it: the cards stay floating, as in [0029](0029-rail-and-floating-cards.md), so the picture and the rail never change place and the fixed screen of [0022](0022-fixed-view-and-overlay-chips.md) holds.

## Decision

1. **One container.** `PictureCard` (`web/src/components/PictureCard.tsx`) is the only container of a card on the picture. A new card wraps its content in it (`id`, `title`, `onClose`, `home`) and inherits all of the following; nothing is written per card.
2. **The title and Close are in a 40 px strip at the card's left edge, and the strip is the drag handle.** The card's content has the card's full height. The title is vertical text; Close is a 40 x 40 button at the top of the strip. A mouse or a finger drags the strip (pointer events, `touch-action: none`). With the handle focused the arrow keys move the card (16 px, Shift 64 px); Escape closes; a double tap or double click on the handle puts the card back where it opens. The old collapse button is gone (the card scrolls instead), and with it the `extra` slot of the collapsed header: the prop is still accepted and not shown, so a card written against the old header still builds.
3. **The card floats over the whole page, in a fixed layer** (`#card-layer`, in front of the stage and the panels, behind dialogs and the tour). The picture's slot is a size container, which would otherwise be the containing block of anything fixed in it, so the card is a React portal into the layer.
4. **Where it may be.** Anywhere on the screen except the header at the top and the tab bar and status line at the bottom (a card never covers the way to another tab, nor the status; with the tab bar at the top, in a landscape phone, the room starts below it). The card is clamped to that room while it is dragged, when the window or rotation changes, and when its own size changes. The page never scrolls because of a card.
5. **Its size.** Its content is as tall as the room allows (`--card-max-h`) and scrolls inside the card (`overscroll-behavior: contain`), its width is 17 rem plus the strip (18.5 rem plus the strip on the right), never wider than the stage.
6. **Where it opens.** Beside the rail, over the picture, at the bottom (the card's `home`: left or right), as before. If the picture is too short for it, it opens where the **Start strip stays uncovered**: in the larger free part of the room, below the strip (a 320 x 556 phone: about 250 px) or above it (a landscape phone), as tall as that part and scrolling inside. Only when neither part is 150 px tall does it open over the strip, as high as the room allows. The card is limited to that part only while it is in its default place: once dragged it may use the whole room, and it can cover the strip. (The first version let a tall card cover the Start strip; the Plate solve test then could not reach the Video/Still switch under it, which is the case this rule is for.)
7. **Its place is remembered per card** in `localStorage` (`rf.card.<id>`, in page pixels) and forgotten on a double tap of the handle. The old key (`rf.cardpos.`, relative to the stage) is ignored.
8. **The Set up chip steps aside while any card is open** (`useAnyCard`), so it is never drawn over a card. *Addendum 2026-12-14: the Set up chip was removed, so this rule has nothing left to apply to.*

## Consequences

- A phone shows a card of about 300 px where it showed 110. Cards still cover the picture and, on a short phone, the Start strip while open; Close, Escape or the rail icon bring them back.
- A card is no longer inside the stage in the DOM: tests find it by role and name, not by `.stage`.
- Not done: a card does not snap to edges, and the position is not shared between devices.
