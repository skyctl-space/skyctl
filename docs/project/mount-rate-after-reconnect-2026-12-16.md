# The tracking rate after a reconnect or a service restart (analysis, 2026-12-16)

Status: analysis only. No code changed (the engine is inside the ADR 0068 split window, and the one driver change that was considered is not clean, see section 5). Nothing here was run on a real mount.

## The observation (owner, 2026-12-15, Moon session, ZWO AM5/AM3)

A package install restarted the `skyctl` service while the mount stayed powered and tracking at the lunar rate. The log said `reconnected mount zwo ... (tracking stays off)`; the status then said `mount.tracking: true`, `mount.rate: "lunar"` with `rate_record_unix: null`; the Moon drifted across the frame at about 0.8 to 1 px/s (the size of the Moon-versus-sidereal difference); `POST /api/mount/tracking {"rate":"lunar"}` did not visibly stop it.

## 1. What the app believes after a reconnect, and where it comes from

Proven from code:

- The driver does not force anything on connect. `Zwo::with_link` asks `:GVP#` and `:GU#` only; tracking is "the `n` flag is absent" (`crates/mount/src/zwo.rs:128-146`, test `already_tracking_mount_is_left_tracking_on_connect`, `:729`).
- The driver CAN read the rate back: `tracking_rate()` sends `:GT#` and maps `0` sidereal, `1` lunar, `2` solar (`zwo.rs:410-419`, test `:751`). The trait default is "cannot report" (`crates/core/src/mount.rs:173`).
- The engine uses it exactly once, in `adopt_mount` (`crates/server/src/engine.rs:4957`): if `:GT#` answers a digit, `mount_rate` is that rate and `rate_record` stays `None` (so `rate_record_unix` is null, as observed). Only when the mount cannot report (`Ok(None)`, an error, or an unknown digit) does it fall back to the app's own record `mount_rates` in the config (`recorded_mount_rate`, `:4672`), and then `rate_record_unix` is set (the "this is the app's record" note).
- So the observed `lunar` with a null record means: the mount answered `:GT#` with `1` in this session. That is the mount's own answer, not a cache.
- After that the rate is never read again: `tracking_rate()` has no other caller, and `mount_rate` is changed only by our own commands (`engine.rs:1311, 2006, 2110, 2147, 2834, 2851`). A change made with the mount's own buttons or hand controller never reaches `status.mount.rate`.

Not proven: the meaning of the `:GT#` digits. `docs/project/zwo-ble-protocol.md:55` says the mapping was "inferred from the order of calls in the capture", while the code comment (`zwo.rs:410`) says "read on a real AM3, 2026-11-26". These two disagree. Also unknown: whether `:GT#` reports the rate the mount is RUNNING, or the rate last SELECTED (a setting that a following `:Te#` applies). If it is the selected value, the status and the sky can disagree, which is the symptom seen.

## 2. Why `mount.tracking` was true while the log says "tracking stays off"

The log text is stale, not the state. `"reconnected mount ... (tracking stays off)"` is a fixed string (`engine.rs:5088` for Bluetooth, `:5112` for the others), from the time connecting forced tracking off. The driver stopped doing that (the comment at `zwo.rs:137-139`: a restart must not stop the mount), and `adopt_mount` reads the state back (`engine.rs:4947-4954`: tracking from the `:GU#` flags). So `tracking: true` was the mount's truth (flag `n` absent) and the log line was wrong. Proposed: change the text to "tracking left as the mount has it" (an engine edit, for the refactor agent; a log string only).

## 3. Does `{"rate":"lunar"}` with no `enabled` send a command?

Yes. There is no cache skip on this path. `Command::MountTracking { enabled: None, rate }` (`engine.rs:2828-2842`) calls `m.set_tracking_rate(want)` unconditionally, which sends `:TL#` and expects no reply (`zwo.rs:402-408`, `Reply::None`). It then sets `mount_rate = want` and `rate_persisted = None` (#437) and answers 200.

Consequences:

- A 200 proves only that the bytes were written. A mount that ignored `:TL#` (the rate applied only by the next `:Te#`, or the command lost on the link) still gives 200 and a status of `lunar`.
- On this path `:Te#` is NOT sent when the mount is already tracking. The path with `enabled: true` sends `:TL#` and then `:Te#` (`engine.rs:2850-2854`). Hypothesis H1 (unproven): the AM3/AM5 selects the rate with `:TL#` but a mount that is already tracking keeps running the rate it started with until `:Te#` is sent again. That would explain both a drift after a restart and a re-send of `lunar` having no visible effect.
- H2: the mount really runs lunar and the drift is something else (the Moon's own declination motion, polar alignment, refraction). A drift of exactly the sidereal-lunar difference makes H2 unlikely, but the pixel scale is not in the report, so it is not excluded.
- H3: `:GT#` returns a stored selection (lunar, from before) while the running rate is sidereal because the mount re-armed tracking at its default after a link event.

None of H1 to H3 can be decided from code.

## 4. What the behaviour should be

1. On connect (and on a restart), read the tracking flag AND the rate, and show them as read from the mount. Never show a rate that was neither read nor sent in this session. The record (`mount_rates`) is already marked as the app's own and is never preferred over a successful read.
2. Add `status.mount.rate_state`: `read` (answered by `:GT#`), `sent` (we sent it this session, no read-back possible), `record` (from the config), `unknown` (none of these, or an unknown digit). `status.mount.rate` stays for existing clients.
3. Read `:GT#` again after every rate command and about every 30 s while idle (one short reply). A mismatch between the rate sent and the one read back is a notice ("the mount reports X after being given Y"), and the status shows what the mount reported.
4. A "rate unknown" display with a one-press "Set the rate again": `:TL#` followed by `:Te#` when the mount is tracking, so that H1 is covered. A stop and start of tracking is acceptable at the user's press, never automatically.
5. A rate-only request on a tracking ZWO mount should, until the hardware check below says otherwise, send the rate command and then `:Te#` (behind the driver, so other drivers are untouched).
6. Correct the stale log line (section 2).

Items 2 to 6 touch `crates/server/src/engine*` and `web/src` and are for the refactor agent after the split window.

## 5. Why no driver fix is in this change

The clean-looking driver change is: after `:TL#`/`:TQ#`/`:TS#`, send `:GT#`, and if the mount answers a different rate, return an error. It was not made because:

- The meaning of `:GT#` is not established (section 1). If it reports a stored selection, or the mapping is wrong, the check would refuse a rate the mount accepted, on every set, for the only real user.
- A read on a link that does not answer costs the port's read timeout on every rate set.
- It changes the bytes of the existing mock test `solar_rate_and_slew` (`zwo.rs:720-726`, `:TS#:R5#:Ms#`).

The driver already never skips a rate command (there is no cache in `set_tracking_rate`), so "a no-op by cache" has no driver change to make. The order `:TL#` then `:Te#` (item 5) is a one-line driver change, but it rests on a hypothesis; decide it after the hardware check below.

## 6. Hardware check (the mount and the Pi, no camera needed for steps 1, 2, 4, 5; about 15 minutes)

Record every reply with `GET /api/debug/mount` (every command and reply) and read with `GET /api/debug/mount-query?what=GT` (allowed, `zwo.rs:384`). Do not slew; the mount stays at rest, tracking on.

1. Set the rate from the mount's own pad or app to sidereal. `GT` should give `0`. Then lunar (`GT` should give `1`), then solar (`2`). This pins the mapping and shows whether `GT` follows the pad.
2. With tracking on and `GT` = `0`: `POST /api/mount/tracking {"rate":"lunar"}`. Read `GT` at once and 5 s later. Same for `solar`, then `sidereal`. Does `GT` change with no `:Te#`?
3. Measure the real rate for each case: the camera on a star or the Moon, or the RA read from `:GAST#` twice a second for 60 s if it follows the rate. Once after step 2 (rate sent, no `:Te#`), once after `POST /api/mount/tracking {"enabled":true,"rate":"lunar"}` (rate, then `:Te#`). If the first run drifts at the sidereal rate and the second does not, H1 is true.
4. Restart the service with the mount tracking at lunar (`systemctl restart skyctl`, mount untouched). Compare `GT`, `status.mount.rate` and the measured drift. `GT` says lunar and the sky says sidereal: H3 is true and `GT` cannot be trusted.
5. Power-cycle the mount and read `GT` and the flag before sending anything: what the mount starts at.
6. Note the firmware (`:GV#`) and the model (AM3 or AM5) with each result.

What each outcome changes: H1 true, item 5 of section 4 becomes the driver's rule; H3 true, `rate_state` is never `read` on ZWO and `sent` shows only after a command of this session; H2 true, nothing changes and the drift is an alignment and ephemeris question.
