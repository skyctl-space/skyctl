# Sizes and devices

## Target devices

| Device | Design size | What it does |
|---|---|---|
| iPad, landscape | **1180 x 820** | the main seat |
| Laptop | 1440 x 900, fine pointer | the same, with more panels |
| Phone | 390 x 844 (floor 320 x 568) | **status and the rescue actions only**; Plan, Frame, Review read-only |
| Solar UI | phone first | unchanged by any of this |

## Size classes

One module (`web/src/shell/sizeClass.ts`) reads them; a panel writes no media query for layout.

| Class | Query | Open panels | Navigation |
|---|---|---|---|
| phone | `(max-width: 699px), (max-height: 520px) and (max-width: 950px)` | 1 | bottom bar (portrait), 56 px rail (landscape) |
| tablet | 700 to 1279 wide | 5 (portrait: 3, not revisited); more start as strips | rail 72 |
| laptop | 1280 to 1679 | 6 | rail 72 |
| desktop | 1680 and up | 8, undocked windows **[later]** | rail 72 |

The cap counts open panels, not strips. Five on a landscape tablet is the owner's decision of 2026-12-17, as `DN-B-Tiered-Main` draws.

## The sky map's minimums (2026-12-19)

From [sky-map.md](sky-map.md); the workspace is the width right of the rail (1108 on the iPad landscape, 1368 on the laptop).

| Placement | Tablet landscape | Tablet portrait | Laptop | Phone |
|---|---|---|---|---|
| Plan, Frame (`ds.framing`) | 560 x 420 | the full width, the column under it (at least 60 percent of the height) | 560 x 420 | the screen, read only |
| Sequence (`ds.framing`, layout A) | at least **60 percent of the workspace's width** (665 px) x 420: the right column 300 to 420 px, 384 by default | as Plan | at least 60 percent (821 px): the column 300 to 520 px, 372 by default | not shown |
| Sky sheet (solar) | the whole screen | the whole screen | the whole screen | the whole screen |

## Density tokens (option B)

Set only in `web/src/shell/shell.css`, chosen by `data-density`. Density never changes what is on screen. Text is **12 px at least** everywhere.

| Token | `fine` (mouse, laptop) | `touch` (tablet, phone) | `gloves` |
|---|---|---|---|
| Button drawn / hit | 32 / 32 | 36 / 44 (the 8 px gaps are the pads) | 56 / 56 |
| Hardware buttons (Stop motion, Pause run, Park, Abort, Go there now) | 44 | 48 | 56 |
| Panel header (menu hit) | 30 | 36 (44) | 56 |
| Top bar / status bar | 44 / 36 | 48 / 40 | 56 / 48 |
| Rail width x row | 72 x 52 | 72 x 56 | 72 x 56 |
| Gap panels / controls | 6 / 8 | 6 / 8 | 12 / 12 |
| Body / small text | 13 / 12 | 13 / 12 | 14 / 12 |
| Right column | 372 | 384 | 400 |

* `fine` and `touch` follow the pointer (`pointer: coarse`, or a phone or tablet class). `gloves` is a Display setting of the device; the Night watch preset picks it.
* Hardware buttons keep their own row, apart from Skip and Refocus.
* Hit areas must not overlap; they are what is measured, not the drawn box.
* No layout judgement (what fits) is accepted from a frame drawn smaller than these.
* Not tried on a real iPad or with gloves.
