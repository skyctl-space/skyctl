# Design study: a landscape phone layout (2026-12-29)

Status: **draft for the owner's decision**. Nothing here is built; no code changes. Mockups and the measured screenshots are in [mockups-landscape-study-2026-12-29/](mockups-landscape-study-2026-12-29/).

## The question

With the native iOS and Android apps coming (they show the box's web app in a web view), should the **phone** layout be fixed to landscape, to give the picture more of the screen and to stop the picture changing size and place between tabs?

The evidence that started it: the owner's iPhone, portrait, in the iOS app during a solar recording. The picture takes about the top third; under it the vitals strip, the recording bar, the optics line, the histogram, fps and temperature, the calibration line and Exposure; then the tabs and a notice. On top of the web page the native app showed a row of its own (box name and connection) and a one-time prompt, about 110 pt together.

## 1. What the phone does today (measured)

Built from main on the simulators (release server, `web/dist`, Chromium emulating a touch phone), during a recording (the recording state mocked on the WebSocket as `e2e/record-tab-shots.mjs` does). The numbers are the picture box (`.live`) in CSS px; "% Camera" is the share of the portrait Camera tab's area. All rows are in `mockups-landscape-study-2026-12-29/built/measurements.json`.

| Viewport | Camera | Aim | Track | Focus | Record | Same on every tab? |
|---|---|---|---|---|---|---|
| 390 x 844 portrait | 330 x 248 (24.9 % of screen) | 330 x 248 | 268 x 201 (66 %) | 245 x 184 (55 %) | **200 x 150 (37 %)** | No: area changes 2.7 times, left edge moves 59 to 124 px |
| 844 x 390 landscape | 245 x 184 (13.7 % of screen, 55 %) | same | same | same | same | Yes, but small |
| 430 x 932 portrait | 352 x 264 (23.2 %) | 352 x 264 | 310 x 233 | 285 x 214 | 235 x 177 | No |
| 932 x 430 landscape | 299 x 224 (16.7 %) | same | same | same | same | Yes |
| Hide controls, 390 x 844 | 332 x 249 | | | | | (no gain in portrait: the width limits it) |
| Hide controls, 844 x 390 | 400 x 300 (147 %) | | | | | no tabs |

What this shows:

- **Portrait changes the picture per tab by design.** ADR 0022 point 2 says the picture's height "is a share of the screen, set per tab"; `styles.css` sets `--pic-h` per tab (`min(40dvh, 75vw)` on Aim down to `calc(30dvh - 58px)` on Record). That is the jump the owner sees. It is independent of orientation.
- **Landscape already exists** (`@media (max-height: 520px) and (orientation: landscape)`, tabs and panel in a right column, tested at 844 x 390, 667 x 375 and 932 x 430 in `round2.spec.ts`) and already keeps the picture the same on every tab, but it is **smaller than portrait's Camera tab** (55 %): the left column stacks the header row (53 px), the vitals strip (45 px), the recording bar (58 px) and the status bar (45 px) around the picture, which leaves it 184 px of the 390, and the rail leaves an empty gap beside it. On a real iPhone the app also pads 47 to 59 px each side for the safe area (`.app { padding-left: env(safe-area-inset-left) ... }`), which these shots do not show.
- Picture tools and the right column in landscape are complete (every tab works); the deep-sky phone status screen (`polar-run.deepsky.spec.ts` uses 844 x 390) also renders there.

Images: [b01-built-portrait-tabs.png](mockups-landscape-study-2026-12-29/b01-built-portrait-tabs.png), [b02-built-landscape.png](mockups-landscape-study-2026-12-29/b02-built-landscape.png), all picture sizes to one scale: [m05-to-scale.png](mockups-landscape-study-2026-12-29/m05-to-scale.png).

## 2. Options

Picture areas are for an iPhone 14/15 (390 x 844 pt; safe area in landscape 47 pt each side and 21 pt at the foot) unless said; a 15/16 Pro (393 x 852, 59 pt insets) gets about 8 % less in landscape, a Pro Max (430 x 932, 59 pt) more.

| | (a) Lock phones to landscape | (b) Landscape designed as primary on phones, portrait kept | (c) Portrait stays primary, one picture size on every tab |
|---|---|---|---|
| Picture (frame) | 390 x 292 with the M1 layout: **139 %** of portrait Camera, **3.8 times** portrait Record, 2.5 times today's landscape | Same as (a) when held sideways; portrait as (c) | 330 x 248 on every tab (100 %); no gain |
| Change between tabs | None (only the right column changes) | None in either orientation (needs (c) too) | None |
| Change when the phone turns | None (locked) | The picture reflows; acceptable, the person caused it | n/a |
| One hand, outdoors, gloves | Poor: a landscape phone needs two hands or a holder; the left half (rail, header buttons) is out of reach of the hand holding it | Free choice: portrait in one hand, landscape on a holder or a clamp on the tripod leg | Good (the design premise of `design/solar.md`) |
| STOP and Stop | Right column foot: the recording bar and the mount's STOP land in the right thumb's arc (M2) | Same in landscape; portrait as today (recording bar under the picture, mount STOP in Aim and the Slew card) | As today |
| Text | Body stays 16 px; the panel is 296 px wide instead of 390 (more wrapping, the Record cells go from 3 to 2 columns); tabs and rail are icons only (as today's landscape and portrait rail) | Same | As today |
| What it costs | (b)'s work plus: every screen must work landscape-only (first-run wizard, Settings, Files, Sky sheet, sign-in, deep-sky phone status), and the web app on an iPhone cannot follow, so portrait stays anyway | A new landscape grid (CSS only, existing components), the browser tests at the landscape viewports for every tab, (c) | A few lines: one `--pic-h` for all tabs; the browser tests that pin sizes |

### Locking the orientation, per platform

- **iOS app.** Per device class in the Info.plist: `UISupportedInterfaceOrientations~iphone` and `~ipad` (the project sets them as `INFOPLIST_KEY_UISupportedInterfaceOrientations_iPhone` = portrait + both landscapes, `_iPad` = all four, today). A lock that the person switches at run time: the app delegate's `application(_:supportedInterfaceOrientationsFor:)` returns a mask read from the setting, and on iOS 16+ the app calls `setNeedsUpdateOfSupportedInterfaceOrientations()` on the root view controller and `UIWindowScene.requestGeometryUpdate(.iOS(interfaceOrientations: .landscape))` to turn now. Keep the iPad unlocked (an iPad that takes part in Split View or Stage Manager has its orientation requests ignored unless it opts out of multitasking, and deep sky is designed for it in landscape and portrait). The web view already spans the safe areas sideways (`ignoresSafeArea(.container, edges: [.bottom, .horizontal])`) and the page pads by `env(safe-area-inset-*)`: right for landscape. **The native app must not add a row of its own above the page in landscape** (the box-name row and prompts seen in portrait would take a third of the height): overlay or sheet only.
- **Android app.** `android:screenOrientation="sensorLandscape"` on the activity, or `requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE` at run time, chosen by `smallestScreenWidthDp < 600` (a phone). From Android 16 (API 36) the system ignores orientation requests on large screens (smallest width 600 dp or more) for apps that target it, so a lock is phones-only anyway. The spike already declares `configChanges="orientation|screenSize|..."`, so the web view is not recreated on a turn.
- **Web app (Safari, Home Screen).** Cannot lock: iOS Safari has `screen.orientation` but not `lock()`, and a Home Screen web app does not honour the manifest's `orientation` (ours says `"any"`). Android Chrome honours `orientation` for an installed web app and allows `screen.orientation.lock()` only in full screen or installed mode. So on an iPhone without the native app both orientations must keep working: a "turn your phone" hint is all the web can do, and it would nag a one-handed user.

## 3. Recommendation

**(c) now, then (b); do not lock (a) by default.** In short:

1. **(c) One picture size on every tab, in portrait** (amend ADR 0022 point 2). It answers "the image changes between tabs" for everybody, including the web app on an iPhone that nothing can lock, for a few lines of CSS. Use the Camera tab's size (330 x 248 on a 390 x 844 phone); the Record, Focus and Track panels give up 50 to 100 px and scroll a little more ([m04](mockups-landscape-study-2026-12-29/m04-portrait-fixed.png)).
2. **(b) Redesign the phone landscape layout so the picture gets the whole height** ([m01](mockups-landscape-study-2026-12-29/m01-landscape-camera.png), [m02](mockups-landscape-study-2026-12-29/m02-landscape-aim.png), [m03](mockups-landscape-study-2026-12-29/m03-landscape-record.png)): 390 x 292 on an iPhone 14 with its safe areas, 139 % of portrait Camera and 2.5 times today's landscape, the same on every tab. It is the layout for a phone on a holder or in two hands, and the one the native apps will mostly show when the phone is clamped at the mount.
3. **Native apps: an opt-in "Keep this phone in landscape"** (per device, off by default; iPad never), with the mechanisms above. Decide whether it becomes the default after one real session in sunlight with the phone on a holder and once in the hand. The web manifest stays `"any"`.

Why not lock now: the solar guide's premise is a phone in one hand, and landscape is a two-hand or holder posture; the web app on an iPhone cannot be locked, so the portrait layout has to stay good anyway; and the screens that are not the picture (first-run, Settings, Files, the Sky sheet, the deep-sky phone status) are designed and tested in portrait.

### The proposed landscape phone layout (M1 to M3)

Existing = built today and kept; new = a new place for an existing part (dashed cyan in the mockups). No new component.

| Part | Where | Existing or new |
|---|---|---|
| Rail | Left column, 52 px, icons only, rare items under Tools | Existing (portrait phone rail); Tools grid now also in landscape (new) |
| Picture | Centre, the whole height above the foot row, letterboxed 4:3; chips top left, stats pill top right | Existing parts; the full height is new |
| Vitals strip | Over the picture's foot (44 px, translucent), as ADR 0078 says ("on the picture", "no height taken from the picture") | New place (today it sits under the picture and takes height) |
| Tabs | Top of the right column, six icons with their marks | Existing (today's landscape) |
| Tab panel | Right column, 296 px, scrolls inside itself | Existing; narrower (today 300 to 400 px) |
| Start strip / recording bar | Foot of the right column, under the right thumb | New place (today under the picture) |
| Header buttons (?, Files, theme, gear, Hide controls) | Foot row under the rail and picture, 40 px icons, then the status line | New place; the wordmark is dropped in phone landscape; the version moves to Settings > Help and records |
| Status bar | Same foot row, beside the header buttons | New place (today a full-width row) |

Grid (CSS sketch, not code): columns `52px | 1fr | 296px`, rows `1fr | 40px`, areas `'rail pic side' 'foot foot side'`, inside the safe area.

### What the documents would say

- **ADR 0022, point 2, amended:** "The picture's size and place do not depend on the tab or on what is shown. On a phone in portrait it is one share of the height for every tab; on a phone in landscape it has the whole height above the foot row." (The browser tests in `round2.spec.ts` and `round3.spec.ts` pin it per tab.)
- **A new ADR, "The phone has two designed layouts; the apps may hold landscape":** portrait (one hand) and landscape (holder, two hands) are both designed and tested on every tab at 390 x 844, 844 x 390, 667 x 375 and 932 x 430; the native apps offer an opt-in landscape hold on phones and never on tablets; the web app does not lock or nag. The landscape grid above. Alternatives considered: (a) a lock by default (one-hand use, the web cannot follow).
- **ui-guidelines.md, Screen anatomy:** replace "in phone landscape the tab bar goes to the right edge" with the table above; under "Sizes, scrolling and phones" add the landscape phone row (panel 296 px; the Record cells in two columns; the header buttons in the foot row). **design/solar.md** gets the same one line under "The screen".

## Open questions for the owner

1. In landscape, is a header with no wordmark acceptable (the mark and name only on the first-run and in Settings)?
2. Should the opt-in landscape hold also exist in the web app on Android (manifest or `lock()` in an installed app), or only in the native apps?
3. Where should the mount's STOP sit on the Aim tab in landscape: last in the panel (M2), or pinned above the recording bar whenever the mount moves (as the Sky sheet's Stop bar)?

## Not tested

Desktop Chromium emulating a touch phone on the simulators only; no real iPhone or Android phone, so the safe areas, the native apps' own rows, sunlight legibility and gloves are reasoned, not seen. The landscape mockups are drawings, not built screens.
