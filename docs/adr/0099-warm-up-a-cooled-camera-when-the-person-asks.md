# 0099. Warm up a cooled camera when the person asks, and warn before disconnecting one that is cold

- Status: Accepted (2026-12-30). The owner accepted it as drawn on 2026-12-30, with every recommendation of the design README: the end condition (power at 3 % or less for 30 s, time cap of twice the chosen length), 5 / 10 / 20 min with 10 the default and remembered per camera, the target ramp for every brand (no QHY-only power ramp), a service stop changes nothing beyond a log line, no warm-up on the solar end-of-recording switches in this version, Shut down's *Warm the camera up first* on by default with the shut down going ahead (and saying why) if the camera stops answering, the button only in the Cooler section, and the ToupTek cooler as the slice after this one.
- Date: 2026-12-30
- Refines: [0040](0040-switch-the-cooler-off-at-once.md) (switching off stays immediate; this adds a separate action, it does not bring back the old ramp of the Off switch), [0055](0055-qhy-cameras-filter-wheels-and-focuser.md) (the QHY keep-alive sends the ramp's target, which the person started)
- Related: [0074](0074-park-and-home-are-separate-and-the-box-parks-a-mount-without-a-park.md) (end of a night: park, then warm up or cooler off), [0080](0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md) (`warm_camera` in a run), [0095](0095-power-outputs-have-their-own-owner-thread.md) (12 V ports switched off before a Shut down), [0056](0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md), [0027](0027-api-description-and-agents.md) (route tags)
- Source: issue #1300, item 3 (a QHY miniCam8M on 1.0.0-beta5, bench test)
- Design and mockups: [docs/project/mockups-warmup-2026-12-30/](../project/mockups-warmup-2026-12-30/README.md)

## Context

A tester with a QHY miniCam8M reports (issue #1300, item 3) that a QHY camera unplugged from USB with its cooler on keeps cooling with no regulation, possibly at high power: he found it at -27 °C after a night with another program, and at -3 °C 25 minutes after unplugging it from SkyCtl. Opening the camera in SkyCtl stopped it. This is known QHY firmware behaviour: the camera cools as soon as it has 12 V and no driver has loaded its operating firmware. QHY's own advice is to ramp the cooler's power down gradually before cutting power, to avoid a thermal shock and frost or condensation in the sensor chamber. The tester suggests a **Warm up and disconnect** action, as NINA and SGP have, that ramps the cooler down to 0 % and optionally waits for the sensor to approach the air temperature before releasing the camera, and a **warning when the person disconnects a camera whose cooler is on**.

What SkyCtl does today:

- **Off is immediate** on every camera (ADR 0040, kept when its standing rule was withdrawn on 2026-12-14). The Cooler section says: "if your camera's maker recommends warming the sensor gradually, raise the target in steps by hand first". Nobody does that by hand at 2 a.m.
- **Disconnect** (Camera tab; the deep-sky Equipment Inspector) closes the camera through the driver's `Drop` and says nothing about the cooler. What the camera does after the SDK handle is closed is the camera's business and is not known for any of our vendors (see the table below).
- **A service stop** (an upgrade, `systemctl stop`, a reboot) closes the camera the same way. For ZWO, Player One and SVBONY the target is kept and put back by itself if the service comes back within 15 minutes on the same boot (ADR 0040, addendum); QHY is excluded from that restore (ADR 0055).
- **Shut down** from Settings > Power and computer may switch the 12 V ports off first (owner's decision of 2026-12-29 for the ASIAIR-style boxes). A cooled camera powered from one of those ports loses its cooler power at once, cold.
- **A deep-sky plan** may end with `warm_camera` (shown as *Warm the camera*) or `cooler_off`; today both are the immediate off.

The owner's standing rules, which this record keeps: the cooler is the person's (the app never changes it on its own, only when the person or a plan the person wrote asks); switching off stays immediate; plans may cool and warm.

### What each camera library offers (from the headers and drivers in this repository)

| Vendor, SkyCtl driver | Target | On/off | Power read | Power write | Air temperature | Notes |
|---|---|---|---|---|---|---|
| ZWO (`asi.rs`, `vendor/zwo/include/ASICamera2.h`) | `ASI_TARGET_TEMP` (whole °C) | `ASI_COOLER_ON` | `ASI_COOLER_POWER_PERC` (read only) | no | no | `ASI_FAN_ON`, `ASI_ANTI_DEW_HEATER` where listed. Run on a real ASI533MC Pro and ASI2600MM (cooling, off). |
| Player One (`playerone.rs`, `PlayerOneCamera.h` in `playerone-sdk-sys` 0.1.1) | `POA_TARGET_TEMP` (whole °C) | `POA_COOLER` (switches the cooler **and its fan**) | `POA_COOLER_POWER` (read only) | no | no | `POA_FAN_POWER`, `POA_HEATER_POWER` (percent, not offered in SkyCtl). Run on a real Uranus-C Pro. |
| QHY (`qhy.rs`, `vendor/qhy/include/qhyccdstruct.h`) | `CONTROL_COOLER` (automatic mode; the SDK's regulation wants the target re-sent about once a second) | off is `CONTROL_MANULPWM` 0 | `CONTROL_CURPWM` (0 to 255) | **yes**, `CONTROL_MANULPWM` (manual power, 0 to 255) | no | The only library that can set the power directly. Never run on a real QHY by the project; the tester's miniCam8M is the first. |
| ToupTek (`toupcam.rs`, `vendor/toupcam/include/toupcam.h`) | `TOUPCAM_OPTION_TECTARGET` (0.1 °C), range `TOUPCAM_OPTION_TECTARGET_RANGE` | `TOUPCAM_OPTION_TEC` | none as a percent: `TOUPCAM_OPTION_TEC_VOLTAGE` over `TOUPCAM_OPTION_TEC_VOLTAGE_MAX` | only the voltage cap (`TEC_VOLTAGE_MAX`, RW) | `TOUPCAM_OPTION_ENV_HT` on some models (air temperature and humidity) | **SkyCtl's ToupTek driver has no cooler today**: it reads the sensor temperature only (`FLAG_GETTEMPERATURE`) and `cooler()` is `None`. A cooled ToupTek (and its OEM brands) shows no Cooler section. |
| SVBONY (`svbony.rs`) | `SVB_TARGET_TEMPERATURE` (0.1 °C) | `SVB_COOLER_ENABLE` | `SVB_COOLER_POWER` | no | no | Never run on a real one. |
| Simulator (`simulator.rs`) | yes | yes | a guess from the distance to ambient | no | no | Its power does not fall when the target is above the sensor: needs a small thermal model for the tests. |

What the camera does **after the app closes it** with the cooler on is not documented by any of the four vendors and was never measured: QHY keeps cooling unregulated (the tester, after a USB unplug; after a close with USB still connected is not known); ZWO and Player One are believed to keep their last target while powered (not checked). This is a hardware-checklist row (Consequences).

## Decision

### 1. One new action, separate from Off: **Warm up**

The Cooler section (Camera tab, solar screen) and the camera's Inspector (Equipment, deep sky) get a plain button **Warm up…** beside the cooler switch. The switch stays exactly as it is: Off is immediate, everywhere, with no ramp (ADR 0040). Warm up is the person's explicit request, so it is not "the app changing the cooler on its own"; nothing ever starts it except the person, a plan the person wrote, or the person's own Shut down (section 5).

Pressing it opens a small sheet (a bottom sheet on a phone, in place of the graph in the Inspector; never a native dialog) with:

- **How long**: *5 min*, *10 min* (default), *20 min* (a segmented control). It is the time over which the target rises; the real end is when the cooler has nothing left to do (below).
- **Then**: *Stay connected* (default from the Cooler section) or *Disconnect the camera* (default when it was opened from the disconnect warning, section 3).
- One line of what happens: "The target rises 1 °C at a time from -10 °C, the power falls, and the cooler is switched off when it has nothing left to do (about 10 min). You can cancel at any time."
- **Warm up** (the ember button of that sheet) and **Cancel**.

### 2. How it warms: a target ramp in the engine, the same for every camera

The ramp lives in the engine (`engine/cooler_warmup.rs`, beside `cooler_restore.rs`) and only uses what the `Camera` trait already has: `cooler()`, `temperature_c()` and `set_cooler()`. **No trait change and no driver change are needed** for ZWO, Player One, SVBONY and QHY.

1. **Start.** The first target is the sensor's temperature now, rounded up to a whole degree (not the old target: a cooler pulling 100 % towards -50 °C drops at once to what holding the present temperature costs, and from there falls steadily). If the cooler was on through the library's own default and not "on in the app" (QHY, ADR 0055), the start sends `{on: true, target_c}` so that the driver's keep-alive follows the ramp; that is the person's action, not the driver picking a target.
2. **Steps.** The target rises by 1 °C at a time. The step time is the chosen duration divided by the number of degrees to the end estimate (below), never shorter than 10 s and never longer than 60 s. **A step waits while the sensor is more than 2 °C below the target** (the sensor has not followed yet), so the power falls with the temperature instead of dropping to 0 % in one jump; the wait counts towards a time cap.
3. **The end estimate** (only used to pace the steps and to say "about N min"): the sensor temperature read when the cooler was last switched on with the power still at 0 % (kept per camera, like `cooler_saved`); otherwise the camera's air temperature where the library has one (ToupTek `ENV_HT`); otherwise 15 °C above the sensor now, within the camera's target range. The tester's QHY read 4.5 °C uncooled in 9.5 °C air, so a temperature alone is not trusted as the end.
4. **The end.** The ramp ends, and the cooler is switched off with the ordinary immediate off, when the **power has been at 3 % or less for 30 s with the target at or above the sensor's temperature** (the cooler has nothing left to do: the sensor is at the air temperature or above the target). A camera that reports no power (none today) ends when the target has reached the end estimate and the sensor is within 1 °C of it. A **time cap** of twice the chosen duration (at least 10 min) ends it too, with the off, and says so.
5. **Then.** With *Disconnect the camera*, the camera is closed once the cooler reads off, exactly as the Disconnect button does (the camera is not reopened by itself). The status bar says "You can unplug it now" (section 6).
6. **Each step is the ordinary cooler request** (`Command::SetCooler` with a `target_c`), so the cooler history, the status and the QHY keep-alive see a normal target. The QHY keep-alive sends the ramp's current target once a second while the ramp runs; it stops with the off, as today.

**QHY could ramp the power directly** (`CONTROL_MANULPWM` from the present `CONTROL_CURPWM` down to 0), which is QHY's own wording. This record does not do it in the first version: one behaviour for every camera is easier to explain and to test, and in automatic mode a rising target lowers the power the same way. It is open question 3; if a QHY tester reports frost or a jump, a `CoolerStatus.power_settable` flag and a `CoolerRequest.power_pct` field would add it for QHY only.

### 3. The warning on Disconnect

When the person presses **Disconnect** (Camera tab, Inspector) and the camera's cooler is on, or the sensor reads more than 5 °C below the end estimate (a cold sensor whose cooler was just switched off), the inline confirmation that exists today (`cameratab.disconnect_the_camera`, role `alertdialog`) gets a first paragraph and three buttons:

- Text: "The cooler is on: the sensor is at -10.0 °C, 42 % power. A camera left powered may keep cooling after SkyCtl lets it go, with nothing regulating it (QHY cameras do). Warm it up first, then unplug it." (One key with `{temp}` and `{power}`; the sentence about QHY is a second key shown only for the `qhy` driver.)
- **Warm up, then disconnect** (ember): starts section 2 with *Then: Disconnect the camera* and the default duration, without a second sheet.
- **Disconnect now** (plain): closes the camera as today and **leaves the cooler as it is** (the app does not change it on its own). The status bar then keeps a warning (section 6) until a camera is opened again or the person dismisses it.
- **Keep the camera connected**.

A recording or a dark/flat run still makes Disconnect ask first as today ("Disconnecting the camera ends ..."); the cooler paragraph is added to the same confirmation.

A USB unplug or a camera that drops cannot be warned about; nothing changes there (the camera-drop notice stays). Opening the camera again shows the cooler's real state, as today.

### 4. A service stop, an upgrade, a reboot

**Nothing is warmed and nothing is switched off by a stop of the service.** The stop has 180 s before systemd kills it (`TimeoutStopSec`), nobody asked for a warm-up, and the restore of ADR 0040's addendum wants the target kept. What changes:

- A warm-up that is running when the service stops **ends there**: the camera keeps the last step's target (QHY: the keep-alive ends with the process, as today). It is not resumed after the restart, and **starting a warm-up removes the camera's `cooler_saved` entry**, like a switch-off, so the restore never cools a camera the person was warming.
- A clean stop with a cooler on writes the event `cooler_left_on_at_stop` (`camera`, `driver`, `temp_c`, `power_pct`) and one INFO line, so a later report can say what the camera was left doing.
- An update from Settings > Updates (ADR 0098) asks first anyway; its confirmation gets one line when a cooler is on: "The camera's cooler stays on during the restart and comes back by itself (not on a QHY camera)." No warm-up is offered there: an update is a minute, not the end of a night.

### 5. Shut down (Settings > Power and computer), and the 12 V ports

When a camera's cooler is on, the Shut down confirmation gets a switch **Warm the camera up first** (on by default, since the person is confirming a shut down of the whole box; the line under it says how long: "about 10 min; the box shuts down when it is done"). With it on:

1. `POST /api/computer/shutdown` (body `{ports_off_first, warm_camera_first: true}`) starts the warm-up with *Then: Shut down* and answers 202 `{"action": "shutdown", "warming_first": true}`.
2. The page and the status bar show the warm-up's progress with **Cancel**, which cancels the shut down too (nothing is switched off; the cooler holds the target it reached).
3. When the ramp ends: the cooler off, then the 12 V ports off one by one (if chosen), then the power-off, as today.
4. If the warm-up cannot finish (the camera stops answering, or the time cap): the shut down **still happens** (the person asked for it and may have walked away; a box left on drains a battery), and the event and the notice written before the power goes say why.

With the switch off, the shut down is as today: with *Switch the 12 V ports off first*, a camera powered from a port loses its cooler power at once, which the line under the switch says ("Its cooler stops at once when its port goes off").

The interlocks stay: a Shut down is refused during a recording or a run (`actions.locked`), so a warm-up never starts during one from here.

### 6. Status, messages and the API

- **Status:** `status.camera.cooler.warmup`, `null` or `{started_unix_ms, from_c, target_c, end_estimate_c, minutes, then: "stay" | "disconnect" | "shutdown", remaining_s}` (`remaining_s` is an estimate and may grow while a step waits).
- **Routes** (`crates/server/data/api-routes.json`, OpenAPI regenerated): `POST /api/camera/cooler/warmup` `{minutes?: 5..30, then?: "stay" | "disconnect"}` (tag `moves`, like the cooler route; 409 while a recording, a run's frames or a dark/flat run go, or with the cooler off and the sensor warm; 400 without a cooler); `DELETE /api/camera/cooler/warmup` (tag `moves`; cancel: the cooler holds the target reached). `POST /api/computer/shutdown` gains `warm_camera_first` (its struct denies unknown fields, so the field is added there). `PUT /api/camera/cooler` during a warm-up cancels it first (a new target or Off is the person taking over), and says so in the event.
- **Events:** `cooler_warmup_started` (`from_c`, `end_estimate_c`, `minutes`, `then`, `by`: `person` | `plan` | `shutdown`), `cooler_warmup_done` (`temp_c`, `seconds`, `ended_by`: `power` | `estimate` | `time_cap`), `cooler_warmup_cancelled` (`temp_c`, `target_c`, `by`: `person` | `new_target` | `off`), `cooler_warmup_stopped` (`reason`: `camera_lost` | `service_stop` | `error`), `cooler_left_on_at_stop` (section 4), `camera_disconnected_cooler_on` (section 3).
- **Status-bar messages** (`messages.ts`; server notices in `messages.en.json`):
  - `cooler.warming` (info, while it runs, on every tab): "Warming the camera up: -1.6 °C, 18 % power, about 5 min left." The tap opens the Cooler section (Camera tab) or the Inspector (deep sky), where Cancel is. Started by Shut down: "Shutting down after the warm-up: -1.6 °C, 18 % power, about 5 min."
  - `notice.cooler_warmup_done` (ok): "The camera is warmed up (8.4 °C) and its cooler is off." `notice.cooler_warmup_done_disconnected` (ok): "The camera is warmed up (8.4 °C), its cooler is off and it is disconnected: you can unplug it."
  - `notice.cooler_warmup_cancelled` (info): "Warm-up cancelled: the cooler holds -1 °C. Switch it off or set a target in Cooler."
  - `notice.cooler_warmup_stopped` (warn): "The warm-up stopped at -1.6 °C: the camera stopped answering. Its cooler may still be on."
  - `notice.cooler_warmup_time_cap` (warn): "The cooler was switched off after 20 min although it still worked (3.0 °C, 9 % power): the sensor may be colder than the air."
  - `camera.disconnected_cooler_on` (warn, until a camera opens or Dismiss): "The camera was disconnected with its cooler on (-10 °C). It may keep cooling: reconnect it to warm it up."

### 7. Recordings, runs and plans

- **While a recording, a run's frames or a dark/flat run go, Warm up is greyed**, with its reason under it: "Not while recording: the sensor's temperature would change during it. Stop the recording first." (The Off switch stays usable, as today.)
- **While a warm-up runs, starting a recording, a burst series, a dark/flat run or a plan run is refused** (409) and the Start control is greyed with its way out on its second line, inside the 58 px strip: "Cancel warm-up first"; the deep-sky run bar's *Start the night* is greyed the same way. A snap is allowed (the picture is display only).
- **The end of a deep-sky plan:** the existing `warm_camera` instruction becomes the ramp (`{"kind": "warm_camera", "minutes": 10}`), run after the park as ADR 0074 orders it; `warm_camera` with `cooler_off: true` stays the immediate off (the plan's "Switch the cooler off"). The Night's end choices become *Leave the cooler on*, *Switch the cooler off* and *Warm the camera*. A run resumed after a power cut warms again from the sensor's temperature at that moment (as persistent-run.md already says). The plan's warm-up is `by: plan` in the events.
- **The solar end-of-recording switch** *Switch the camera's cooler off when the recording finishes by itself* stays the immediate off in the first version (open question 5).

## Alternatives considered

- **Make Off a ramp again** (the pre-0040 behaviour): rejected by ADR 0040 and the owner; Off must be immediate when the person wants it.
- **A setting "warm up on disconnect", or warm up by itself before every close or stop:** the app would change the cooler on its own, and a service stop has 180 s.
- **Ramp the power, not the target, for every camera:** only QHY can set the power; ZWO, Player One and SVBONY cannot.
- **End on the sensor temperature alone** ("within 2 °C of ambient"): the camera has no air sensor (except some ToupTek models), the box has none, and the tester's QHY reads 5 °C below the air uncooled. The power reaching zero is the one signal every camera with a power reading gives.
- **Ask the browser to run the ramp:** a closed phone would stop it; the engine owns the hardware (one thread, one place).
- **Switch a QHY cooler off when the service stops**, because nothing regulates it afterwards: tempting, but it is the app changing the cooler by itself, and we do not know what a QHY does after a close with USB connected. Measure first (open question 4).

## Consequences

- One engine module, two routes, a field in the shut-down body, one status field, a handful of keys and events; no trait change; the drivers untouched. ToupTek gets nothing until its driver has a cooler (a separate slice: `TOUPCAM_OPTION_TEC`, `TECTARGET`, the voltage ratio as power); the warm-up then works unchanged.
- The simulator needs a thermal model in which the power falls when the target is above the sensor (and an air temperature), so the browser and engine tests can see a ramp end by itself (tests wait for conditions, never times; the ramp's step time takes a test hook like `SKYCTL_QHY_COOLER_KEEPALIVE_MS`).
- The manual (`docs/guide/camera.md`, the glossary entry *Cooler*, the deep-sky Equipment page), `docs/reference/api.md`, ADR 0040's text in the Cooler section ("raise the target in steps by hand first" becomes "press Warm up") and the tour's glossary change.
- **Hardware-checklist rows** (none of this can be checked without a real cooled camera): per vendor, what the camera does after SkyCtl closes it with the cooler on and USB still connected (does it hold the target, run free, or stop), after a service stop, and after a USB unplug; whether the power reading falls to 0 % with the target above the sensor (the end condition); a whole warm-up from -10 °C on a ZWO, a Player One and a QHY (time, power curve, any frost on the window); a Shut down with *Warm the camera up first* and the 12 V ports off on an ASIAIR-style box.
- Untested on any real camera; designed from the headers and the drivers in this repository.

## Open questions

The questions for the owner, each with a recommendation, are in the [design README](../project/mockups-warmup-2026-12-30/README.md#open-questions-one-at-a-time-each-with-a-recommendation): the end condition, the pace, a power ramp for QHY, a service stop with a QHY cooler on, the solar end-of-recording switch, the Shut down default, where the button lives, and the ToupTek cooler.
