---
name: SkyCtl
description: An imaging server's web UI for the Sun, the Moon, planets and deep sky, used at night and in daylight from a phone, an iPad or a laptop.
colors:
  ember: "#F2652A"
  ember-hover: "#ff7d49"
  ember-ink: "#0E0C0B"
  night-bg: "#0E0C0B"
  night-surface: "#181513"
  night-raised: "#242020"
  night-line: "#473f3b"
  night-line-soft: "#2b2624"
  ink: "#ffffff"
  ink-muted: "#cdc5c0"
  ink-faint: "#a39a95"
  control-line: "#6b7380"
  disabled-ink: "#9a918b"
  track: "#5b6370"
  link: "#9fd0ff"
  state-ok: "#62e38f"
  state-warn: "#ffd04d"
  state-bad: "#ff7466"
  state-info: "#5fd8ee"
  danger: "#c5221f"
  target-1: "#e8894f"
  target-2: "#5fd8ee"
  target-3: "#b48cff"
  target-4: "#5c9a32"
  target-5: "#f2f59b"
  target-ink: "#0E0C0B"
  red-bg: "#060000"
  red-surface: "#0e0000"
  red-raised: "#160000"
  red-line: "#5c0000"
  red-ink: "#ff0000"
  red-ink-dim: "#f40000"
  red-control-line: "#c00000"
typography:
  body:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "13px"
    lineHeight: 1.38
  card-title:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "13.5px"
    fontWeight: 600
  secondary:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "12px"
  badge:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "11px"
    fontWeight: 700
    letterSpacing: "0.04em"
  big-number:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontSize: "24px"
    fontWeight: 700
    lineHeight: 1.1
  wordmark:
    fontFamily: "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif"
    fontWeight: 800
    letterSpacing: "-0.03em"
rounded:
  chip: "99px"
  card: "9px"
  control: "8px"
  bar: "4px"
spacing:
  gap: "6px"
  gap-ctl: "8px"
  pad: "10px"
  tap: "44px"
components:
  button-primary:
    backgroundColor: "{colors.ember}"
    textColor: "{colors.ember-ink}"
    rounded: "{rounded.control}"
  button:
    backgroundColor: "{colors.night-raised}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
  badge:
    textColor: "{colors.ink-muted}"
    typography: "{typography.badge}"
    rounded: "{rounded.chip}"
    padding: "1px 8px"
  chip:
    textColor: "{colors.ink}"
    rounded: "{rounded.chip}"
    height: "30px"
    padding: "0 11px"
  card:
    backgroundColor: "{colors.night-surface}"
    rounded: "{rounded.card}"
---

# Design System: SkyCtl

The values above are copied from `web/src/styles.css` (`:root`, `:root[data-theme='red']`, `:root[data-theme='day']`) and `web/src/shell/shell.css` (`.ds`). **The CSS is the source; this file names what the values are for.** If they disagree, the CSS wins and this file is fixed in the same pull request.

This file is the **shared foundation**. The two products have **separate UI guidelines** (owner, 2026-12-22): one palette, one type, one set of state words, but different screens, because the solar and planetary screen is fully operated from a phone and the deep-sky screen is not.

| You are changing | Read, in this order |
|---|---|
| `web/src/deepsky/`, `web/src/shell/` | this file, then [docs/project/design/deepsky.md](docs/project/design/deepsky.md), then the mockup it names for your screen |
| `web/src/App.tsx`, `web/src/components/`, `web/src/sky/` | this file, then [docs/project/design/solar.md](docs/project/design/solar.md), then [ui-guidelines.md](docs/project/ui-guidelines.md) |
| `web/src/boxsettings/`, `web/src/setup/` (used by both) | this file and both guides; Settings is one modal for both products ([ADR 0056](docs/adr/0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md)) |

What is approved but not built yet is listed in [design-gap-2026-12-22.md](docs/project/design-gap-2026-12-22.md). The newest approved deep-sky pictures are the **visual mockups of 2026-12-22** ([docs/project/deep-sky/visual/](docs/project/deep-sky/visual/index.html): top bar, Monitor, Equipment as a drawing, Logs, Review, the telescope drawing), with their [build plan](docs/project/deep-sky/visual/build-plan.md); where they differ from an older mockup they win. Planning is **Targets / Frame / Night** ([docs/project/deep-sky/planning/](docs/project/deep-sky/planning/README.md), approved 2026-12-23), which supersedes the Plan and Frame map component with its rail ([design/deepsky.md](docs/project/design/deepsky.md) lists where).

## Overview

**Creative North Star: "The instrument panel under the night sky."** A dark, warm, quiet surface that holds a picture of the sky and a few numbers a person watches for hours. The picture or the map is the largest thing on every screen; the chrome is near-black and recedes. One ember accent says "this is the thing to press" or "this is running now"; state colours speak only when something has a state. It is an **Operate** surface: scanability, fixed places and familiar controls beat expression. Character lives in precise details: the ember mark, uppercase state badges, numbered targets, one big number above a small graph.

**Key Characteristics:**
- Near-black warm neutrals (`#0E0C0B` to `#2b2624`), white ink, one ember accent (`#F2652A`) shared with the brand mark ([brand.md](docs/project/brand.md)).
- Flat surfaces separated by hairlines; depth only for things that float (sheets, pop-overs, chips over the picture).
- The screen never scrolls; what comes and goes is a chip over the picture ([ADR 0022](docs/adr/0022-fixed-view-and-overlay-chips.md)).
- A greyed control is dashed and says why under it ([ADR 0021](docs/adr/0021-use-profiles.md)).
- Three themes: night (the default), day, and the strict red night theme.

## Colors

Warm near-black neutrals, white ink in three levels, one ember accent, four state colours.

### Primary
- **Ember** (`--accent`): the one filled button per region, the selected segment, the active rail item's left bar, a selected row's border, progress fill, the RUNNING badge. Its ink is `--accent-ink`. Never decoration.

### Neutral
- **Night ground** (`--bg`): page, inputs. **Surface** (`--surface`): cards, run bar, sheets. **Raised** (`--raised`): plain buttons, the active rail item.
- **Line** (`--line`) for borders that must be seen (badges, chips); **soft line** (`--line-soft`) for card edges and dividers; **control line** (`--control-line`, 3:1) for the border of every control.
- **Ink** (`--fg`), **muted** (`--muted`, secondary text), **faint** (`--faint`, labels and reasons). **Disabled ink** (`--disabled-fg`) is greyed text that still reads.

### State
- **OK** (`--ok`): connected, done, locked. **Warn** (`--warn`): needs you, a warning line (prefixed by a triangle). **Bad** (`--bad`): failed, data may be lost. **Info** (`--info`): good to know. **Danger** (`--danger`): the filled STOP / Stop motion fill on the solar side.

### Target colours (deep sky)
Every target has its number AND a colour, the same in every view: `--target-1` orange `#e8894f`, `--target-2` cyan `#5fd8ee`, `--target-3` violet `#b48cff`, `--target-4` green `#5c9a32`, `--target-5` yellow `#f2f59b`; the sixth target is orange again (owner, 2026-12-22: two more colours for the 4th and later targets). The number's ink is `--target-ink`. The green is a darker leaf than **OK** and the yellow a much paler lemon than **Warn**, so neither reads as a state, and the number always shows. In the red theme all five are `#ff0000`: the number carries the target. Component: `TargetDisc` (`web/src/deepsky/TargetDisc.tsx`), a 22 px disc; a night strip bar takes the same colour with `data-colour`. Checked by `web/scripts/check-theme-contrast.mjs`.

### Named Rules
**The One Ember Rule.** At most one filled ember button per region and one per state of a workspace; a second action is a plain button.
**The Word Beside the Colour Rule.** Colour is never the only signal: a state has a word (a badge), a shape (`ToneIcon`: check, triangle, diamond, ring, dot) or a number. This is what makes the red theme possible.
**The One Name Rule.** On screen the machine is the *computer* in every sentence (owner, 2026-12-30); *box* is a word of the docs and the ADRs only. One thing, one word: search `en.json` before naming.
**The Notice Tone Rule.** A server notice keeps the tone of its level: `error` is **Bad**, `warning` is **Warn**, `info` is **Info**, `ok` is **OK**. Never all of them amber.
**The No Literal Colour Rule.** Components use the CSS variables only. A fixed colour that cannot be avoided gets its red override in the red block at the end of `styles.css`.

### The red night theme (`data-theme="red"`)
Strict red, **green = blue = 0 in every colour** (owner, 2026-12-16): two ink levels (`#ff0000` text, `#f40000` dim text; owner's decision of 2027-01-02: dim raised from `#e00000` 4.1:1 to 4.5:1 or more on every ground, selected rows included; greyed text (`--disabled-fg`) stays `#c00000`, about 3:1 (3.04 to 3.22), dimmer on purpose so that it reads as off, with the dashed border and the reason; `#c00000` is also the control line and track, which are not text), near-black red grounds. There is no orange, green, blue, grey or white anywhere in the chrome. Rank comes from size, weight and outline: a primary or selected control is a 2 px outline, a greyed one is dashed, a danger is a double line, and **STOP / Stop motion is the only filled control** (bars that show a quantity excepted). The sky map and pictures are drawn in red (multiply over grayscale). Checked by `web/scripts/check-theme-contrast.mjs` and `web/e2e/theme-red.spec.ts`. Picture: `docs/project/deep-sky/cohesion/shots/01-monitor-red.png`.

### Day theme (`data-theme="day"`)
Light grounds (`#f6f3ef`, `#ffffff`), dark ink, ember darkened to `#b03d0b`. For sunlight on the solar side; checked once on main, not in every pull request.

## Typography

**One family: the system UI font** (the box has no internet, no web font is loaded). Weight 800 with -0.03em tracking only for the wordmark "Sky**Ctl**" ("Ctl" in ember).

### Hierarchy
- **Big number** (700, 24px): the ONE number a card exists for (guiding RMS, frames stacked, HFR). One per card.
- **Card title** (600, 13.5px): a card header; never wraps, ends in an ellipsis.
- **Body** (400, 13px on the deep-sky shell `--font`; 16px base on the solar screen, phone first): controls and values.
- **Secondary** (400, 12px, muted or faint): the detail line of a row, a reason under a greyed control, the status bar.
- **Badge** (700, 11px, uppercase, 0.04em): state in one word.

**The 12 px Floor Rule.** No text under 12 px except the 11 px badge and the 10.5 px labels of the night strip's axis.

## Layout

The page is a fixed grid as tall as the window: header, body, status bar. Only a card's content, a tab panel or a sheet scrolls inside itself. Density comes from the shell (`.ds`, [ADR 0073 density B](docs/project/deep-sky/sizes.md)): **fine** (mouse) draws controls 32 px; **touch** draws 36 px with a 44 px hit; **gloves** 56 px. Taps are never under 44 px on a touch screen. Gaps are 6 px between cards and 8 px between controls; a card's padding is 10 to 12 px. The two products lay the body out differently: see their guides.

## Elevation & Depth

Flat. Cards sit on the ground with a 1 px soft line and no shadow. Shadows mark only what floats over the picture or the page: a sheet (`0 -12px 30px rgba(0,0,0,.55)`), a pop-over or task sheet (`0 10px 28px rgba(0,0,0,.6)`). Chips and map buttons over the picture use a translucent dark ground (`rgba(8,6,6,.82)`) instead of a shadow. Overlays dim to black (`--scrim`), never to grey.

## Shapes

Chips and badges are pills (99px). Cards 9 to 10px. Controls (buttons, inputs, segmented groups) 7 to 8px. Bars (progress, night strip bars) 3 to 4px. Sheets 14px on their top corners. Numbered target discs and state dots are circles.

## Components

### Buttons
- **Primary:** ember fill, `--accent-ink` text, 700 weight. One per region.
- **Plain:** `--raised` fill, `--control-line` border, white ink.
- **Ghost / link:** transparent; a link is underlined `--link`.
- **Stop motion / STOP:** never greyed, never asks; outlined red-brown on the deep-sky run bar (`.stopm` in the mockups), the filled danger on the solar screen; the only filled control in the red theme.
- **Greyed:** dashed border, `--disabled-fg`, the reason written under or beside it once (`gate-why`, `aria-describedby`). A title tooltip is not a reason.

On deep sky, a short list whose items are edited one at a time is rows you tap with one editor box for the selected row ([design/deepsky.md](docs/project/design/deepsky.md#elements)). A switch that does not apply is greyed and dashed, with its reason under it.

### State badges
`Badge` (`web/src/components/Badge.tsx`, one component for both products; it replaces `.badge`, `.upd-badge`, `.sbar-ver-badge`, `.warm-badge`, `.eq-badge` and `.runbar-badge`; tones `ok`, `warn`, `bad`, `info`, `run`, `plain`): an uppercase word (CSS `text-transform`, the catalog is in sentence case) in a pill, coloured border and ink, no fill, 11 px 700 0.04em on deep sky and the same in `rem` on the solar screen. Running and *in progress* use the ember. The words come from the state table of each guide ([solar](docs/project/design/solar.md#state-words-solar), [deep sky](docs/project/design/deepsky.md)); the same word everywhere for the same state.

### Task box
A task that runs for minutes on the screen where it was started: `--surface` ground, 1.5 px border in the tone of its state (ember while running, info when cancelled, warn when stopped), the badge and the time left on the first line, one big number (24 px rule), a bar of 4 px, one plain Cancel. Never a second ember button inside it.

### Confirmation with three answers
`.confirm` with a column of buttons: the safe answer first as the primary of that question (filled), the risky answer second as a danger outline, *Keep ...* last and plain (`ColdCameraAsk`, the same in both products).

### Chips
A pill over the picture or the map with a translucent dark ground; it never moves a control. Solar: `chipsFor` / `notesFor` in `StatusStrip.tsx`. Deep sky: `.lv-chip` (`web/src/deepsky/deepsky.css`), `.ds-chip` (map search).

### Segmented control
One bordered group, the chosen segment filled ember (outlined in red theme). Solar: `Segmented` (`ui.tsx`); deep sky: `.seg` / `.mode-seg`.

### Icons
20 px line icons, `currentColor`, one per rail item with a word under it (`web/src/shell/icons.tsx`, `Rail.tsx`). State marks are shapes (`ToneIcon`), not tinted icons.

### Telescope drawing
A side view of the rig on Equipment and in the optical setup: thin technical lines (1 to 1.5 px, `--muted` / `--faint`), true proportions, callouts on leader lines. The built-ins are the generic refractor, reflector (SCT, Maksutov) and Newtonian; a person's own telescope is declarative JSON made with an AI assistant and drawn by our renderer only ([ADR 0091](docs/adr/0091-a-user-made-telescope-drawing-is-validated-json-per-optical-setup.md)). Its optional picture style takes colours **by name** from a drawing palette of ours (`black`, `white`, `grey`, `silver`, `red`, `orange`, `gold`, `blue`, `green`, `carbon`, `accent`), each a CSS variable (`--pal-*`) with its red-theme override (pure red, G = B = 0); never a colour code from the answer. Pictures: `docs/project/deep-sky/visual/shots/03-equipment.png`, `15-equipment-redcat.png` and its `-red` twin.

### Brand mark
Ember disc with the telescope cut out; `logo-mark.svg` (small variant) in the header. Change the master in `assets/brand/`, never a copy ([brand.md](docs/project/brand.md)).

## Do's and Don'ts

### Do:
- **Do** use the CSS variables for every colour, and check night and red in every UI pull request.
- **Do** say a state with a word or shape as well as a colour.
- **Do** keep one ember primary per region, and write the reason under every greyed control.
- **Do** put what comes and goes over the picture as a chip.
- **Do** read your product's guide and the mockup it names before you build, and show the built screen beside it in the pull request.

### Don't:
- **Don't** invent a new style, colour, radius or font size; if the approved language lacks something, ask the owner and record the answer in the guide.
- **Don't** let the page scroll or the picture change size.
- **Don't** put orange, green, blue, grey or white in the red theme.
- **Don't** hide a control because of the profile (greyed with a reason; the decided exceptions are in the guides).
- **Don't** draw anything "coming soon" as a control.

*Owner's decisions of 2026-12-30:* One Name Rule (computer), Notice Tone Rule, one `Badge`, the task box and the three-answer confirmation, from the [whole-UI review](docs/project/ui-review-2026-12-30.md).
