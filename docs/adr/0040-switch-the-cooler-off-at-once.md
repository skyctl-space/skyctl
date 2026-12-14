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
