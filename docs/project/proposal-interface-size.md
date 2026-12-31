# Proposal: a size for the interface (Gloves, Standard, Compact), per device

**Status: proposed (2026-12-31), nothing built.** The owner decides first; `web/src` and the tests are unchanged. Mockups: [mockups-ui-size-2026-12-31/](mockups-ui-size-2026-12-31/README.md).

The owner's request: *the UI looks "chubby" next to a native iOS app; can we have a setting for the size of the interface (gloves, normal, small), chosen during the first setup? Gloves is today's size and the one the tests run; Normal could be the default of the setup.*

## In short

1. **The phone is not much bigger than iOS; the laptop and the iPad are.** On a 390 x 844 phone our controls are iOS's minimum (44 px) and our body text is 16 px (iOS: 17 pt). What looks heavy there is weight, not size: every button is drawn at its full 44 px hit with a 1.5 px border and 650 to 800 weight text. On an iPad or a laptop the solar screen uses the **same phone numbers** (16 px text, 44 px buttons, 52 px tabs, 53 px header) where macOS draws 13 px text and 22 to 28 px controls: about 1.6 to 2 times a native desktop app.
2. **Mechanism: one size attribute on `<html>` with three steps and an Automatic choice, made of tokens**, not `zoom`: the root font size (the solar CSS is mostly `rem`, so most text and padding follow for free), the drawn control height, the hit height (never under 44 px on a touch screen; an invisible pad when the drawn box is smaller), and a dozen chrome heights. The picture, the sky map, STOP and the hardware buttons do not shrink. Deep sky already has exactly this (density B: `fine`, `touch`, `gloves`): the proposal extends it to the solar screen and gives both one setting.
3. **It is a setting of the device, not of the computer**: a gloved phone and a laptop look at the same box. It lives in **Settings > Display** (scope *This device*, beside Language, which is already per phone; ADR 0056 allows device-scope sections), and is offered as step 2 of the Setup wizard with a live preview.
4. **Defaults: Automatic**, which is **Standard on a touch screen** (the owner's "Normal") and **Compact with a mouse**. Gloves is one tap away, never chosen by itself.
5. **Tests: the suite stays on Gloves** (today's size, no test changes), and one new spec checks the other two sizes on a few key screens with geometric rules (nothing overflows, text 12 px or more, touch hits 44 px or more and not overlapping). About 2 minutes, in the full tier and in the fast gate only when a stylesheet or the size code changes.

## 1. The audit

Measured on the simulators with the built app (Chromium, `deviceScaleFactor` 2, night theme), solar screen, Camera, Aim and Record tabs; deep-sky Monitor. Heights in CSS px.

### The solar screen

| Part | Phone 390 x 844 | iPad 1180 x 820 | Laptop 1440 x 900 | iOS (HIG) | macOS |
|---|---|---|---|---|---|
| Body text | 16 | 16 | 16 | 17 pt | 13 pt |
| Plain button in a tab | 44 (15.2 px, weight 650, 1.5 px border) | 44 | 44 | 34 drawn (medium), 44 hit | 22 to 28 |
| Header | 49 (icon buttons 40 x 40) | 53 | 53 | nav bar 44 | toolbar 38 to 52 |
| Tab bar | 52, label **10.9 px** | 52 | 52 | 49 | segmented 24 to 28 |
| Rail item | 52 x 48, label **10.6 px**; scroll arrow **52 x 22** | 72 x 54 | 72 x 54 | | sidebar row 28 |
| Start strip | 58 | 58 | 58 | toolbar 44 | |
| Vitals cell | 44 | 36 | 36 | | |
| Record tab row | 50 | 44 to 50, labels wrap to two lines | 44 to 50 | list row 44 | 24 to 28 |
| Disclosure summary | 44 to 56 | 48 | 48 to 61 | list row 44 | |
| Status bar | 44 | 44 | 44 | | 22 |
| Segmented control | 44 | 44 | 44 | 32 | 22 to 24 |
| Switch | 44 row, 50 x 30 knob | | | 31 | 22 |

On the phone the fixed parts (header 49, picture slot 351 with its vitals, tabs 53, status bar 44) leave the tab panel **347 px**, 41 % of the screen.

### The deep-sky screen (density B, already built)

| | iPad 1180 x 820 (`touch`) | Laptop 1440 x 900 (`fine`) |
|---|---|---|
| Body text | 13 | 13 |
| Top bar / status bar | 48 / 40 | 44 / 36 |
| Rail item | 72 x 56 | 72 x 52 |
| Buttons | 36 to 56 drawn | 28 to 52 drawn (most 32) |

Deep sky is close to native already. Its Gloves draws 56 px controls, **bigger than the solar screen today**.

### Where it is the hit target, where it is only padding or type

- **The hit target (keep on touch):** 44 px for anything pressed on a touch screen; the strip, STOP, the slew pad and the recording ring larger, as decided.
- **Could shrink without hurting touch:**
  - the drawn box (36 inside a 44 hit, as iOS and our own deep-sky `touch` do);
  - type and weight (15 px body and 600 for plain buttons on a phone; 13 to 14 px with a mouse);
  - borders (1 px on plain buttons, 1.5 px kept for the primary and the selected);
  - the 16 px panel padding (12 px);
  - the 58 px strip (52, still the same height in every state, as ADR 0078 asks);
  - the 50 px Record rows (44).
- **With a mouse, nothing needs 44 px.** The laptop and iPad sizes are the biggest gap, and **Automatic fixes them without anyone choosing**.

### Fixes for everyone, with or without a setting

1. **The 12 px floor is broken today:** the tab labels (`.68rem`, 10.9 px) and the rail labels (10.6 px) on the phone. A size that lowers the root font makes it worse: about 200 `rem` font sizes are below `.86rem`. They need a floor (`max(12px, …)`) and a check (`web/scripts`), whatever is decided.
2. **Targets under 44 px:** the rail's scroll arrow (52 x 22) and the header's icon buttons (40 x 40, a decided exception of #334).
3. **The iPad gets the phone's type in a wide panel.** At 1180 x 820 the Record tab's labels wrap ("How much and how / often"). A tablet with Automatic gets Standard; Compact makes them one line.
4. **Plain buttons at weight 600 with a 1 px border**, and the ember fill for the one primary. This alone makes the phone look lighter, at the same sizes.

## 2. The mechanism

**One attribute, `data-size` on `<html>`** (`gloves`, `standard`, `compact`). It is set before the first paint from the device's choice (`auto`, `gloves`, `standard`, `compact`) and the pointer.

| Token | Gloves (solar today) | Standard | Compact |
|---|---|---|---|
| Root font (`html`; every `rem` follows) | 16 | 15 | 14 (13.5 with a mouse) |
| Control drawn / hit, touch | 44 / 44 | 36 / 44 | 34 / 44 |
| Control drawn / hit, mouse | 44 / 44 | 36 / 36 | 30 / 30 |
| Header, tabs, status bar | 49, 52, 44 | 44, 46, 40 | 38, 40, 32 |
| Start strip (same in every state) | 58 | 52 | 48 (40 with a mouse) |
| Rail item | 48 (phone), 54 | 44 | 40 (the rail stays 72 px wide on a wide screen: at 56 its labels are cut, board m03) |
| Panel padding, gap | 16, 8 | 12, 8 | 10, 6 |
| Plain button border, weight | 1.5, 650 | 1, 600 | 1, 600 |
| STOP, Stop motion, slew pad, recording ring | as today | as today | as today |

- **Deep sky:** Gloves is its `gloves`, Standard its `touch` and Compact its `fine`. Its Display switch ("Gloves") becomes the four-way choice, and the Night watch layout keeps choosing Gloves. One key for both products.
- **How it is applied:** tokens, not `zoom`.
  - CSS `zoom`, or a viewport scale, would shrink the picture and the sky map. It would change the coordinates the overlays, the slew pad and the drawing tools work in, and it could not keep the 44 px hit while drawing smaller.
  - Most of the solar CSS is already `rem` (about 1800 `rem` values and 1170 `px` values in `styles.css`), so the root size carries the type and the paddings.
  - The fixed heights (75 `min-height: 44px`, 19 of 48, 12 of 52, 11 of 56 and a few more) become the tokens above.
- **Hit areas:** a control drawn smaller than 44 px on a touch screen gets an invisible pad (`::before` with a negative inset, as deep sky's `--pad-hit`).
  - Only where the gap to its neighbours leaves room for it.
  - Edge-to-edge rows (tabs, vitals, rail, status bar, segments) keep drawn = hit = 44 on touch.
  - "Touch" is `(any-pointer: coarse)`, so a touch laptop counts as touch.
- **What does not scale:**
  - the picture and its overlays, and the sky map;
  - STOP, Stop motion, the slew pad and the hardware buttons;
  - the 12 px floor and the red theme's rules.
  - ADR 0022's guarantees hold *within* a size: the page never scrolls, the picture is one size on every tab, and the strip is one height in every state. The picture may be a little larger at a smaller size (laptop Aim: 899 x 674 Gloves, 926 x 695 Compact). The size is a choice of the device, not something that comes and goes.
- **Where it is kept:** the device store, plus a copy in `localStorage` so the first paint is already at the right size. The device store is IndexedDB, which is read after the first paint, and would flash the wrong size.

### Per device, and where it lives

- **Scope: the device (this browser).** Not the box: the same computer is driven from a gloved phone at noon and a laptop at night.
- **Place: Settings > Display, in the *Access* group beside Language** (both "this device"), with a *This device* badge. It replaces the deep-sky group's Display section. It is not in More, which holds the box's session settings.
- **Automatic:** a touch screen gets Standard, a mouse gets Compact. Gloves is chosen by a person, never by detection.
- **Option, decision 5:** *Gloves at night*, which switches to Gloves while the red theme is on (as the deep-sky Night watch layout does).
- **Desktop app (Tauri), Windows and macOS:** one webview is one device, so Automatic gives Compact.
- **Phone wrappers (iOS, Android) and the Home Screen app:** touch, so Standard.
- **A later idea:** on iOS, follow Dynamic Type (Safari's `font: -apple-system-body` reports it) to choose Standard or Gloves.

## 3. Defaults and the first run

- **The wizard:** a new **step 2, *Size of the controls***, after Welcome, so the rest of the setup is already at the chosen size (board p01).
  - It shows four choices (Automatic, Gloves, Standard, Compact) and a live preview: the Start strip and the exposure row at that size.
  - The whole sheet changes size as soon as a choice is made.
  - It is saved on the device only, not on the server.
- **Preselected: Automatic.** On a phone or tablet that is the owner's "Normal" (Standard); on a laptop it is Compact. **Recommendation: yes to Normal (Standard) on touch, through Automatic**, so that a mouse is not given touch sizes.
- **The other devices** (the phone the *Put it on your phone* step sends you to) never see the wizard. They start on Automatic with nothing asked, following the no-nagging rule. That step's text says where the size is changed.
- **Devices that already used the app** (decision 3): recommended, they keep Gloves until a person changes it. A device with any `rf-*` key in `localStorage` is an existing one. Nothing shrinks under somebody in the middle of a season; the release notes say where to change it.

## 4. Tests

- **The suite pins Gloves:** an init script stores `gloves` before every page. Today's ~860 test definitions then see today's sizes: no test churn, no new runs. This matches "Gloves is the one we test for".
- **One new spec, `ui-size.spec.ts`**, for Standard and Compact (Gloves is the rest of the suite).
  - **Viewports:** 320 x 568 and 390 x 844 (touch), 1180 x 820 (touch), 1280 x 800 (mouse).
  - **Screens:** the six solar tabs, a Record sheet, Settings, a floating card, the deep-sky Monitor and Targets.
  - **Rules, geometric only (no pictures to compare):**
    - the document never scrolls (`fixed()` and `overflow.ts`);
    - no visible text under 12 px;
    - on touch, every enabled control's hit box (drawn or padded) is 44 x 44 or more, and no two hit boxes overlap;
    - the strip is the same height in every state, and the picture is the same on every tab;
    - the rail reports how many items it shows (printed, not failed).
  - About 2 x 4 x 11 = 88 page checks at about 1.5 s each: **about 2 to 2.5 minutes on one runner**.
  - It runs in the full tier (main, nightly, the merge queue, `ci:full`), and in the fast gate only when `web/src/**/*.css`, `components/ui.tsx` or the size code changes (a `ci-scope.sh` path rule).
- **The risks each size brings:**
  - Gloves: overflow on 320 px phones and long translations. It is today's size, and `narrow-phone.spec.ts` and the pseudo-locale already cover it.
  - Standard and Compact:
    - a component that forgets its pad (a hit under 44);
    - pads that overlap in dense rows (the exposure fine buttons, segments);
    - small `rem` labels falling under 12 px;
    - rail labels cut at narrow rail widths.
- **A static check, in a few seconds:** `web/scripts` lists every `rem` font size that would fall under 12 px at the smallest root and has no `max(12px, …)`. Cheap, so it goes in the docs-and-scripts job.
- **Later**, once Standard is what most phones see: move the phone project to Standard and keep one Gloves pass of the phone specs in the nightly run.

## 5. Decisions for the owner

| # | Decision | Recommended | Alternatives |
|---|---|---|---|
| 1 | Names on screen | **Gloves, Standard, Compact**, plus **Automatic** | Gloves, Normal, Small (the request's words); Large, Medium, Small |
| 2 | Scope | **This device** (Settings > Display, Access group) | the box (Settings, box scope: one size for every phone and laptop); per profile |
| 3 | What existing devices get after the update | **Gloves (unchanged)**, a note in the release notes | Automatic for everyone (laptops shrink at once) |
| 4 | Default for a new device | **Automatic** (Standard on touch, Compact with a mouse) | Standard everywhere (the request's "Normal"); Gloves |
| 5 | *Gloves at night* (Gloves while the red theme is on) | **Later**, not in the first build | now; never |
| 6 | Does Gloves change? | **No:** solar Gloves = today, deep-sky Gloves = today's `gloves` (56). Each is the largest of its product | make solar Gloves 56 like deep sky (a larger step than today, with new overflow risk) |
| 7 | Where it is asked at first run | **Wizard step 2**, with a live preview | Welcome screen; only Settings |
| 8 | Fixes for everyone first (the 12 px floor on tab and rail labels, the 22 px rail arrow, button weight 600 and 1 px plain borders) | **Yes, as a first small PR** before the setting | fold them into the size work |
| 9 | Tests | **Suite pinned to Gloves + `ui-size.spec.ts`** (full tier; fast gate on CSS changes) + the static `rem` check | run the whole suite at each size (three times the browser time) |

## The build, once decided (for the record, not started)

1. **The fixes for everyone**, with the `rem` floor check.
2. **The tokens**, with Gloves equal to today: a refactor that the existing suite proves changes nothing.
3. **The setting:** Settings > Display, the size token set at first paint, Automatic, and the deep-sky density joined to it.
4. **The wizard step**, `ui-size.spec.ts`, the `ci-scope` rule, and `docs/guide` (Settings and the setup page).

An ADR records decisions 1 to 4 and 6 when they are taken. This page is not that ADR.

*Tested: simulators and desktop Chromium emulation only. No real phone, iPad or gloves were used. The Standard and Compact pictures are the built app with a prototype stylesheet injected (`src/standard.css`, `src/compact.css`, `src/compact-touch.css`), not a build.*
