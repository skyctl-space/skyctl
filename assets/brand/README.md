# SkyCtl brand files

One mark: a solid ember disc (`#F2652A`) with a refractor on a tripod, two stars and a chevron cut out of it. All drawings are on a 64 x 64 grid. The description, palette and wordmark are in [docs/project/brand.md](../../docs/project/brand.md).

| File | What it is |
|---|---|
| `mark.svg` | the mark, transparent, ember; for dark or mid grounds |
| `mark-light.svg` | same, `#C2410C`, for white and light grounds |
| `mark-mono.svg` | one colour `#14110F` |
| `mark-on-dark.svg` | the mark on a `#0E0C0B` square |
| `mark-small.svg` | the same drawing with a heavier telescope, tripod and chevron, for about 32 px and below (web favicon, app header) |
| `tile.svg` | app icon: the mark on a dark rounded square (the 192 and 512 PNGs) |
| `tile-square.svg` | the same full bleed, no rounding (the iOS touch icon: iOS rounds it) |
| `tile-maskable.svg` | full bleed with the mark at 70 %, inside the 80 % safe zone of an Android maskable icon |
| `lockup-on-dark.svg`, `lockup-on-light.svg` | the mark and "Sky" + "Ctl" side by side. The text is converted to outlines (Hanken Grotesk SemiBold, SIL OFL 1.1, lightly emboldened), so the files need no font |
| `render.mjs` | makes the PNGs and the `.ico` below from these SVGs |

The mark SVGs use an SVG mask for the knocked-out drawing, which every browser supports. The lockups carry live paths only, no text.

## Where the copies are

`render.mjs` writes `web/public/apple-touch-icon.png` (180), `icon-192.png`, `icon-512.png`, `icon-maskable-512.png` and `docs/img/favicon.ico` (16, 32, 48 px). The SVG copies are plain copies: `web/public/favicon.svg` and `web/public/logo-mark.svg` are `mark-small.svg`, `docs/img/logo.svg` is `tile.svg`, the README header reads `mark.svg` and `mark-light.svg` directly.

## Regenerate the PNGs

```sh
cd web && npm ci && cd ..
node assets/brand/render.mjs                                   # Playwright's Chromium (npx playwright install chromium)
CHROME="/path/to/chrome" node assets/brand/render.mjs          # or an installed Chrome / Chromium
```

Change a master SVG first, copy it where the table above says, then run the script and commit the result.
