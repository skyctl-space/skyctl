# 0040. Switch the camera's cooler off at once

- Status: Withdrawn (2026-12-14, owner): the standing rule below no longer applies, nothing replaces it; the decision that switching the cooler off is immediate stays as behaviour
- Date: 2026-12-10

## Context

Since the ASI533MC support, switching a cooled camera's cooler off while the sensor was cold (below 15 degrees) did not switch it off: the app raised the target 1 degree every 15 s and switched off when the sensor was near room temperature. The aim was to spare the sensor window and seal a thermal shock and to avoid dew on a cold window. It cost a state machine in the engine (`cooler.rs`, a `warming_up` status field, an `immediate` API field, a "Switch off now" button), and the power-off-when-done and cooler-off-when-done flows had to wait for it, up to 45 minutes.

A tester with a Player One Uranus-C Pro reports that modern sealed sensors do not need it, and the owner agrees. The feature was never run on a real cooled camera.

## Decision

Switching the cooler off is immediate everywhere: the Camera tab's switch, `PUT /api/camera/cooler` with `on: false`, and the switch-the-cooler-off-when-done and power-off-when-done flows, which call the camera's own off and do not wait. The Pi may power off as soon as the cooler is off. The warm-up is removed, not made a setting.

The standing rule stays: the app never switches a cooler on or changes its target by itself, it only reports it. The Cooler panel and the manual say that switching off is immediate and that, if the camera's maker recommends warming up gradually, the user raises the target in steps by hand first.

The API field `immediate` is gone from the documented body; a request that still sends it is accepted (the body struct does not deny unknown fields) and the field is ignored. The status field `cooler.warming_up` and the power-off phase `waiting_cooler` are removed.

## Alternatives considered

- Keep the ramp as a setting, off by default: more code and UI for something the owner and the tester do not want.
- Keep the ramp for ZWO cameras only: no evidence either way, and one behaviour is easier to explain.

## Consequences

Less code and a shorter power-off. A sensor that is cold when the cooler goes off warms quickly; the manual says to let it reach room temperature before covering or opening the camera. Not run on a real cooled camera. ADR 0027 tags the cooler route `moves`; that does not change.

## Withdrawn (2026-12-14)

The owner withdrew the standing rule ("the app never switches a cooler on or changes its target by itself, it only reports it") with no replacement: it conflicted with a future deep-sky sequence that cools and warms the camera as part of a plan the user wrote and started. What a camera maker's own library does by default (for example QHY's library switching a cooler on after connecting) is the camera's business and RustFlare does not override it. The text above is kept as history. The other decision, that switching the cooler off is immediate and there is no gradual warm-up, stays as plain behaviour.

## Addendum (2026-12-15): the cooler comes back after a restart of the service

A package install restarted the service during a session. The sensor had been cooled to 0 C; the settings file kept no cooler state, so after the restart the cooler was off and the sensor warmed to 25 C (darks and flats taken before no longer matched the lights after). The owner decided that the cooler is put back by itself after a restart of the service.

- **What is kept.** In the settings file: `cooler_saved`, per camera (`driver/id`, like `camera_controls`), the target of a cooler the person switched on, written when they switch it on or change the target; and `cooler_stopped`, `{at, boot}`, written when the engine shuts down.
- **A person's off wins, and is immediate.** Switching off (the button, the API, or the switch "off when the recording finishes by itself", which sends the same request) removes the camera's entry. A cooler that was off is never switched on by the restore.
- **When it fires.** The first time a cooled camera opens after the start, with its cooler off, and only if the service stopped less than 15 minutes ago (the window of `resume`) on the same boot of the computer (`/proc/sys/kernel/random/boot_id`). A power-off or a reboot is a clean slate (a new boot id): the camera is warm, nobody is at it, and nothing is switched on by itself. A crash writes no stop record and restores nothing. A saved entry that is not used is dropped, so an old one never acts later.
- **How.** One `SetCooler` request with the saved target, the same one the person's switch sends: no ramp, one time. One INFO log line, the event `cooler_restored` and one status-bar notice (`notice.the_cooler_was_switched_back_on_at`).
- **Not QHY.** QHY's library may switch a cooler on by itself and the app writes no cooler parameter until the person switches it on (ADR 0055): a QHY camera is neither saved nor restored. A camera that already has its cooler on when it opens is left alone.

Not run on a real cooled camera (simulator and engine tests only). The code is in `crates/server/src/engine/cooler_restore.rs`.

**Amended 2026-12-22 (a restore that is not done says why).** On the owner's box an upgrade restarted the service with a ZWO ASI2600MM cooled to 0 C; afterwards the cooler was off and the events had neither `cooler_restored` nor `cooler_restore_failed`, so nothing told which condition stopped it. Nothing about WHEN the cooler is put back changes. What is added is only said: a clean stop with a cooler kept writes the event `cooler_stop_recorded` (`at`, `saved`: the cameras kept), and an open that puts nothing back while a cooler is kept writes `cooler_restore_skipped` with `camera` and `reason`: `no_stop_record` (a crash, or systemd's kill at the end of `TimeoutStopSec`: the engine's shutdown never ran), `stopped_too_long_ago` (with `stopped_s_ago`), `another_boot`, `stop_record_from_the_future`, `already_on` (first open after a start only), `qhy`, `camera_has_no_cooler` and `nothing_kept_for_this_camera` (both with `kept_for`: a camera that opened under another `driver/id` than the one cooled).

**Addendum 2026-12-30 ([ADR 0099](0099-warm-up-a-cooled-camera-when-the-person-asks.md)).** The rule stands: off is immediate, everywhere. What changed is the hint: where this ADR said a user whose maker recommends a gradual warm-up "raises the target by hand", the screen now offers **Warm up**, a button that raises the target 1 C at a time and switches the cooler off when its power has fallen. It is only ever started by the person, by their plan's End or by their own Shut down; nothing in the app warms a camera by itself.
