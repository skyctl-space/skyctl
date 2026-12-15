# Brand

The **SkyCtl** mark is a solid ember disc with a small refractor telescope on a tripod cut out of it, two four-pointed stars above it and a chevron (the "go" of a command prompt) to its right. It is one mark, used at every size: the app header, the tab icon, the Home Screen icon, the manual, the README, the package, the landing site and the GitHub pictures. Its masters are in [`assets/brand/`](https://github.com/skyctl-space/skyctl/tree/main/assets/brand) (the folder's README lists every file and how to make the PNGs).

| | Dark background | Light background |
|---|---|---|
| Background | `#0E0C0B` | `#FFFFFF` |
| Mark (the disc) | `#F2652A` | `#C2410C` |
| Wordmark "Sky" | `#FFFFFF` | `#1A1412` |
| Wordmark "Ctl" | `#F2652A` | `#C2410C` |
| One colour (print, engraving) | `#14110F` | |

Wordmark: **"Sky" in white and "Ctl" in ember, in a heavy sans, tight tracking (-0.03em)**, written "SkyCtl" (capital S and C) in prose. In the app the header sets it in the system font at weight 800 (the Pi has no internet, so no web font is loaded). The lockup SVGs in `assets/brand/` draw it from Hanken Grotesk SemiBold (SIL Open Font Licence) with the text converted to outlines, so they need no font. Code, crates and commands stay lowercase (`skyctl-server`, `/opt/skyctl`).

## The files

| Use | File |
|---|---|
| The mark, on dark or any ground | `assets/brand/mark.svg` (transparent, ember) |
| On a light ground | `assets/brand/mark-light.svg` (`#C2410C`) |
| One colour | `assets/brand/mark-mono.svg` |
| With its own dark ground | `assets/brand/mark-on-dark.svg` |
| Small sizes (about 32 px and below) | `assets/brand/mark-small.svg`: the same mark with a heavier telescope and chevron; the web app's `favicon.svg` and the header's `logo-mark.svg` are this file |
| App icon | `assets/brand/tile.svg` (rounded), `tile-square.svg` (full bleed, for iOS), `tile-maskable.svg` (badge at 70 %, inside Android's safe zone) |
| Mark and wordmark | `assets/brand/lockup-on-dark.svg`, `lockup-on-light.svg` (text as outlines) |

The app's copies are in `web/public/` (`favicon.svg`, `logo-mark.svg`, `apple-touch-icon.png`, `icon-192.png`, `icon-512.png`, `icon-maskable-512.png`, listed in `manifest.webmanifest`) and the manual's in `docs/img/` (`logo.svg`, `favicon.ico`). They are made from `assets/brand/` by `node assets/brand/render.mjs`; change the master, never a copy. The header mark's accessible name is the text `app.mark`.

At 16 px the badge is a recognisable orange disc with a dark telescope shape but no detail; at 32 px the telescope, tripod and both stars read. That is why the small variant exists (a heavier stroke of the same drawing, never a different symbol).

The UI uses the same orange as its accent colour. The red bullseye and crosshair over the live view are a separate, functional choice (they must stand out against an orange-tinted H-alpha image). The mode colours (Moon, planet, deep sky) may tint the mark on the landing site only; the app icon stays ember.
