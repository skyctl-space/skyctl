# Live overlay: mockups (2026-12-31)

Mockups for [the live overlay design note](../live-overlay-design-2026-12-31.md). Nothing here is product code, and nothing is built until the owner approves the design.

**How they were made.** `shots.mjs` drives the running app on the simulators: the simulated Moon (scene 2, a waxing phase) and the simulated Jupiter (scene 3), tracked by the real tracker, and the real screen in the night and red themes, at desktop (1280 x 800) and phone (390 x 844) size. `overlay-mock.js` then draws the proposed layer over the live picture, in screen pixels, from the tracker's disc (`/api/status` `sun`). The commands to run them are at the top of `shots.mjs`.

**What is illustrative.**
- The simulator's Moon is a featureless sphere. The features are the app's own (`/api/sky/moon` for a night with the same phase, 17 January 2027, plus seven maria and craters from the IAU Gazetteer), projected with north up and no libration.
- The simulator's Jupiter has two fixed moon dots. Io and Europa are named on them, and Ganymede's transit and shadow and Callisto's arrow are added to show those states.
- The times in the chips are made up.
- The `spike-*.png` shots are the opposite: positions **computed** by the spike (Meeus 44 for the real date), drawn by the spike's own component. So they do not match the simulator's fixed dots.

| Shot | What |
|---|---|
| `o01-moon-desktop.png` (`-red`) | Moon, desktop, More: the terminator's features first at full strength, the maria far from it dimmed, nothing on the dark side, no label within 4 % of the limb |
| `o02-moon-phone.png` (`-red`) | Moon, phone, Few: eight labels, 12 px |
| `o03-jupiter-desktop.png` (`-red`) | Jupiter: Io, Europa, Ganymede in front of the disc and its shadow, Callisto's arrow at the edge, the timing chip |
| `o04-jupiter-phone.png` (`-red`) | The same on a phone |
| `o05-north-chip-phone.png` | The orientation is not known: the moons dimmed, the chip "North assumed: set it" |
| `o05-north-phone.png` | The card the chip opens, in the panel under the picture (so the picture stays whole): the compass, Mirrored, Done |
| `o06-controls-moon.png` | The Display card: the new row, Few/More, the note "never in the recording" (the new rows are outlined) |
| `o06-controls-sun.png` | The same row on a Sun profile, greyed with its reason (ADR 0021) |
| `spike-desktop.png`, `spike-phone.png`, `spike-desktop-red.png` | The spike running on the simulators. On the phone its labels, sized in frame pixels, are about 6 px: hence the 12 px screen-pixel rule |

**Red theme.** The layer uses `--fg` (pure red, `#ff0000`) on a `--bg` halo (`#060000`), so the layer itself is G = B = 0. The simulator's grey picture is the existing picture, not part of the layer.

**Not checked:** a real Moon or Jupiter, Safari, the day theme, long translations.
