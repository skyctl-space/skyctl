# Warm up and disconnect: design (2026-12-30)

The owner accepted this design as drawn on 2026-12-30. The decision text is [ADR 0099](../../adr/0099-warm-up-a-cooled-camera-when-the-person-asks.md) (Accepted); the build follows the slices below. The request is issue #1300, item 3: a QHY miniCam8M unplugged with its cooler on keeps cooling with no regulation; QHY advises ramping the cooler down before cutting its power; the tester asks for a *Warm up and disconnect* action and a warning when disconnecting with the cooler on.

The owner's rules this keeps: the cooler is the person's (the app never changes it on its own); switching off stays immediate (ADR 0040); plans may cool and warm.

## The design in five lines

1. **Warm up…** is a new, separate action beside the Cooler switch (Camera tab; the deep-sky Camera Inspector); Off stays immediate.
2. The engine raises the target 1 °C at a time from the sensor's present temperature (paced over 5, 10 or 20 min, waiting when the sensor lags), and switches the cooler off when its **power has stayed at 0 to 3 % for 30 s**. This is the same for every camera, through the existing `Camera` trait, with no driver change.
3. **Disconnect** with the cooler on asks first: *Warm up, then disconnect* / *Disconnect now* (the cooler is left as it is, and a warning stays) / *Keep the camera connected*.
4. **Shut down** offers *Warm the camera up first* (on by default when a cooler is on): warm-up, then cooler off, then the 12 V ports, then power off. A **service stop** changes nothing, and a warm-up it interrupts is not resumed or restored.
5. During a **recording** Warm up is greyed with its reason; during a warm-up Start is greyed; a deep-sky plan's `warm_camera` end step becomes this ramp.

## The screens

The solar screen at 390 x 844 (phone first; the Cooler section follows `CoolerPanel.tsx`), the deep-sky Equipment page at 1180 x 820 (the approved language of [deep-sky/visual](../deep-sky/visual/), its `lib.py` reused; the Inspector follows `CameraInspector.tsx`), and Settings at 1440 x 900 (as in [mockups-updates-2026-12-29](../mockups-updates-2026-12-29/)). Night theme. A dashed cyan outline marks what is new. Every time, temperature and power is invented. The story is the same on every board: a QHY miniCam8M held at -10 °C with 42 % power at 05:07, warmed over 10 minutes towards an estimate of 9 °C.

| Board | What it shows |
|---|---|
| [w01 phone](w01-action-phone.png) | The action: *Warm up…* beside the switch; the sheet (over how long, then what, one ember button) |
| [w01 desktop](w01-action-desktop.png), [w01b desktop](w01-sheet-desktop.png) | The same in the deep-sky Camera Inspector |
| [w02 phone](w02-progress-phone.png) | Progress: temperature and power in big type, the target, a bar from the start to the estimate, the graph (sensor rising, power falling), *Cancel warm-up*; Start greyed in the 58 px strip; the status-bar message on every tab |
| [w02 desktop](w02-progress-desktop.png) | Progress in the Inspector (the ring turns ember), the callout says it, the run bar's *Start the night* greyed, the status bar |
| [w03 phone](w03-cancel-done-phone.png), [w03 desktop](w03-cancel-desktop.png) | Cancelled (the cooler holds the target reached); done with *Then: disconnect* ("you can unplug it") |
| [w04 phone](w04-disconnect-warning-phone.png), [w04 desktop](w04-disconnect-warning-desktop.png) | The warning on Disconnect with the cooler on, and the status bar after *Disconnect now* |
| [w05 phone](w05-recording-phone.png) | A recording runs: *Warm up…* greyed with its reason; Off stays usable |
| [w06a](w06-shutdown-confirm-desktop.png), [w06b](w06-shutdown-warming-desktop.png) | Settings › Power and computer › Shut down: *Warm the camera up first*, then the shut down waiting for it with Cancel |
| [w07](w07-status-bar.png) | Every status-bar message of a warm-up, with its id and tone |

Not drawn: the deep-sky Night's end choices gaining *Warm the camera* (a third choice in an existing list), the red theme (only tokens are used), and the update confirmation's one added line.

Regenerate: `python3 src/gen.py && SKYCTL_WEB=<a checkout's web/ with node_modules> node src/render.mjs` (Playwright's Chromium from `PLAYWRIGHT_BROWSERS_PATH`).

## What each camera library allows

From the headers and drivers in this repository (the table with the control names is in the ADR):

- **ZWO:** target, on/off, power read only. Fan and anti-dew where listed.
- **Player One:** target, on/off (the cooler and its fan together), power read only.
- **QHY:** target in automatic mode (re-sent once a second by our keep-alive), power read, **and power write** (`CONTROL_MANULPWM`), the only one.
- **ToupTek:** the SDK has the TEC switch, target and range, and a TEC voltage (a power proxy), plus an air temperature on some models. **SkyCtl's ToupTek driver has no cooler today**, so a cooled ToupTek shows no Cooler section and gets the warm-up only once that is built.
- **SVBONY:** target, on/off, power read.

The warm-up needs only target, on/off and a power reading, so it works the same on all of them. What a camera does after the app closes it with the cooler on is undocumented for all four vendors and was never measured.

## Open questions (one at a time, each with a recommendation)

1. **The end condition.** End when the cooler's power has stayed at 3 % or less for 30 s with the target at or above the sensor (the sensor no longer needs cooling), and not on a temperature (the tester's QHY reads 5 °C below the air when uncooled). A time cap of twice the chosen time also ends it, with a warning. **Recommended: yes.**
2. **The pace.** Offer *5 / 10 / 20 min*, with 10 as the default. Each step is +1 °C, held between 10 and 60 s, and waits while the sensor is more than 2 °C below the target. Nobody on the project has a maker's figure; the old ADR 0040 ramp was 4 °C a minute. **Recommended: 5 / 10 / 20, default 10, remembered per camera.**
3. **QHY: ramp the power, not the target?** QHY's wording is "ramp the power down". In automatic mode, raising the target lowers the power the same way, and one behaviour is easier to explain and test. **Recommended: the target ramp for every camera now; add a power ramp for QHY (`CONTROL_MANULPWM`) only if a QHY tester sees a jump or frost.**
4. **A service stop with a QHY cooler on.** After the library closes, possibly nothing regulates the cooler (the tester's unplug case). Switching it off at stop would be the app changing the cooler by itself. **Recommended: change nothing; log `cooler_left_on_at_stop`, and ask the #1300 tester to measure what a QHY does after a close with USB still connected (a hardware-checklist row) before deciding anything more.**
5. **The solar end-of-recording switch** (*Switch the camera's cooler off when the recording finishes by itself*) and *Power off when done*: should they offer *Warm up* as well as the immediate off? **Recommended: not in the first slice; the deep-sky plan end gets *Warm the camera*; add it to the solar switch only if asked.**
6. **Shut down's switch default.** *Warm the camera up first* is on by default when a cooler is on: the person is confirming a shut down, so this is their action. **Recommended: on by default.** If the camera stops answering during the warm-up, the shut down still happens (a box left on drains a battery) and says why first: **recommended: yes.**
7. **Where the button lives on the phone.** It sits beside the switch in the Cooler section and is not a rail item (it is used once a night). The disconnect warning is the second way in. **Recommended: yes, no rail item and no chip.**
8. **ToupTek.** Build the ToupTek cooler (switch, target, voltage ratio as power, fan) as its own slice before or after this one? **Recommended: after; the warm-up needs no change for it.**

## Implementation slices (after the decisions)

1. **W1, engine and API:** `engine/cooler_warmup.rs` (the ramp, cancel by `PUT /api/camera/cooler`, the refusals of a recording or run start), `status.camera.cooler.warmup`, the two routes in `api-routes.json` and the OpenAPI copy, the events and notices. Starting a warm-up drops `cooler_saved`. The simulator's thermal model (power falls when the target is above the sensor; an air temperature). Engine tests that wait for conditions.
2. **W2, the solar screen:** the Cooler section's button, sheet and progress box; the disconnect confirmation; the greyed Start; the messages; keys in `en.json` (and es, fr); browser specs on `sim_cooled` at the phone and desktop viewports.
3. **W3, deep sky:** the Inspector (button, sheet, progress, disconnect), the callout, the run bar's refusal, `warm_camera` as the ramp in the run and the Night's end choices.
4. **W4, Shut down:** `warm_camera_first` in the shut-down body, the switch and the progress in Settings › Power and computer, the order (warm-up, cooler off, ports, power off).
5. **W5, docs and checklist:** `docs/guide/camera.md`, the glossary's *Cooler*, the deep-sky Equipment page, `docs/reference/api.md`, ADR 0040's hint text, and the hardware-checklist rows (per vendor: after a close, after a stop, after an unplug; a full warm-up on ZWO, Player One and QHY; a Shut down with the ports).
