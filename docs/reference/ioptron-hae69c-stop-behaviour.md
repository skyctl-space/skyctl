# iOptron HAE69C: stops that may not take, and what SkyCtl does about it

Read this before changing `stop()` in `crates/mount/src/ioptron.rs`, `crates/server/src/stopwatch.rs` or `verify_our_stop` in `engine.rs`. Decision: [ADR 0030](../adr/0030-confirm-our-own-stops-never-interfere.md). Issue: #255. Status: built 2026-12-07; **the confirmation ran on the real mount on the night of 2026-12-23 (local, pad releases) and on 2027-01-01 (UTC, a STOP about 3 s into a Go to: `:Q#` 303 ms, `:qR#` 319 ms, `:qD#` 309 ms, `mount_stop_confirmed` at 995 ms, 0 retries) and no stop was missed, so the resend path has never run** (see *On the real mount* below).

## What was observed

Source: the Pi's own command log (`mount.jsonl`, every command, reply and milliseconds), nine days of logs from 2026-11-26 to 2026-12-07, read on 2026-12-07.

| Command | Samples | Fastest / median / slowest reply (ms) |
|---|---|---|
| `:Q#` (stop all) | 44 | 40 / 74 / 318 |
| `:qR#` (stop RA) | 208 | 300 / 311 / 321 |
| `:qD#` (stop Dec) | 247 | 300 / 309 / 324 |
| `:ST1#` (tracking on) | 12 | 309 / 319 / 619 |
| `:ST0#` (tracking off) | 2 | 610 / 616 / 616 |

A line looks like `{"t":"2026-12-07T03:59:08.045Z","cmd":":qR#","reply":"1","ms":313}`. So the mount needs 300 to 600 ms for most commands, and the answer `1` says it received the command, not that it obeyed it.

Two more facts:

* **`:ZS00000#` cut a pulse short badly.** A long guide pulse ended early with `:ZS00000#` moved the picture about four times too far: the mount did not stop when told. Since then `guide_for` sends the pulse with its real length and the mount ends it itself (the guider, and since #253 the calibration, do this). `Mount::pulse_guide` (PR 22b, not called by anything yet) sends the same timed command with a length per axis; more than 99,999 ms is refused, never shortened.
* **The owner reports** (2026-12-07) that with ASIAIR, slew commands sent to the HAE69C sometimes do not stop and he pulls the power. This was not seen with SkyCtl, but it is the same mount.

## On the real mount, night of 2026-12-23 (local)

Source: the Pi's event journal and mount command log (`events.jsonl`, `mount.jsonl`), read on 2026-12-25. The HAE69C was connected over USB for about 6 h 10 min (Moon, Saturn and Jupiter; 0.32.0, then a local build of main).

| What | Count | Result |
|---|---|---|
| Stops of ours (slew pad releases, `:qR#`/`:qD#`, all at the pad speed `:SR3#`, 8x) | about 80 | every one answered `1`, in 301 to 321 ms (median 312) |
| `mount_stop_confirmed` | 121 | `latency_ms` 335 to 719 (median 376), `retries` 0 every time |
| `mount_stop_retry`, `mount_stop_unconfirmed` | 0 | |
| `mount_moving_not_ours` while the HAE69C was connected | 0 | |
| A full stop series (`:Q#`, `:qR#`, `:qD#`) | 1 | answered in 312, 309 and 319 ms; the mount was not slewing |
| Go tos (and Search home) | 6 (and 1) | each ended by itself; none was stopped by us |

In the mount log the status digit of `:GLS#` read 2 (slewing) during a pad press, and the first read after each stop (0.1 to 0.4 s later) read 1 (tracking); every later "slewing" read inside the 5 s window followed a new pad press of ours.

What this shows: the confirmation runs on the real mount, a stop at 8x takes effect before the next read, and the normal latency is about 0.4 s, not the 0.7 to 1.5 s expected below (the pad's release sends one axis stop, not the three commands). What it does not show: anything about the hypothesis. No stop was missed, so the resend has never run; no STOP was pressed during a Go to (a fast slew, the case the ASIAIR report is about), no faster pad speed was stopped, and no cable was pulled. Those stay on the checklist.

## Hypothesis (NOT proven)

The firmware may drop a command that arrives while it is busy with another one (300 to 600 ms), so a single stop sent right after a slew command or a status read can be lost. Nothing in the logs proves this: no log yet shows a stop that was answered `1` and then not obeyed. The log lines to look for are in "What to measure" below. If the real mount never needs a retry, the hypothesis is wrong or the cause is elsewhere (ASIAIR's own sequence of commands, for instance), and the code is harmless.

## What the code does

Only after **a stop that SkyCtl sent itself**: the Stop button (`POST /api/mount/stop`) and the release of a slew pad arrow (`POST /api/mount/slew` with speed 0). It does not touch guide or calibration pulses (they end by the timed pulse itself), and a Go to that finishes by itself needs nothing.

1. The engine remembers when the stop was sent. For 5 s (the window) it reads the mount's state every 700 ms instead of every 2 s (on the HAE69C the state is the 18th digit of `:GLS#`: 2 slewing, 4 flipping).
2. As soon as the mount reports it is not slewing: event `mount_stop_confirmed` with `latency_ms` (from the moment the stop was sent, so it includes the 0.7 s the three stop commands take) and `retries`.
3. If it still reports slewing, and at least 700 ms have passed since the last stop, one more `:Q#` is sent (it stops both axes), at most three times. Each is an event `mount_stop_retry` with `attempt`, `since_stop_ms`, and the mount's `reply` (or the `error`).
4. If it still moves after the third retry (or when the 5 s window ends): event `mount_stop_unconfirmed` and a warning notice that says to stop the mount by hand or with its power switch. Nothing more is sent.
5. Releasing one slew pad axis while the other still moves is not watched: a resent `:Q#` would stop the other axis too.

## What the code does NOT do (and must not)

* **It never interferes with another controller.** The mount may be driven by a hand controller, ASIAIR or the iOptron app at the same time. The watch runs only inside the window after a stop we sent. If the mount reports slewing and nothing of ours is moving it (no Go to, flip, pulse, calibration or slew pad move), **nothing is sent**; the event `mount_moving_not_ours` is logged at most once a minute and nothing is shown on the screen. Do not remove the window or this rule to "simplify": stopping someone else's move is worse than the problem this solves.
* It does not retry blindly. `stop()` still sends `:Q#`, `:qR#`, `:qD#` once; the retry happens only after the mount's own flag says it still moves, and never faster than 700 ms.
* It does not stop a mount whose driver cannot tell (`slewing` is unknown): nothing to confirm, nothing resent. The `Mount` trait has one optional method for this, `stop_again` (default: `stop`); only the iOptron driver overrides it (a single `:Q#`).

## How to read it

* `GET /api/debug/events` (or `logs/<date>/events.jsonl`): `mount_stop_confirmed` (the stop-to-halt latency of every stop of ours, in `detail.latency_ms`), `mount_stop_retry`, `mount_stop_unconfirmed`, `mount_moving_not_ours`.
* `GET /api/debug/mount` (or `logs/<date>/mount.jsonl`): every command and reply with milliseconds. A retry shows as a second `:Q#` at least 700 ms after the stop, between the `:GLS#` reads.
* A normal stop on the HAE69C should show `latency_ms` around 700 to 1500 and `retries` 0: the three stop commands take about 0.7 s and the state is read after that.

## What is still to measure on the real mount (#226)

See the row in [hardware-checklist.md](../project/hardware-checklist.md). In short: slew at each speed and release; press STOP during a slew; pull the cable mid-slew (the stop cannot reach the mount: expect `mount_stop_unconfirmed` or a lost-contact message, and know what the mount does by itself); then read the events. The question to answer: does a stop answered `1` ever leave the mount slewing, and does one `:Q#` 700 ms later end it? If `retries` is always 0 over many stops, record that here and keep the code as it is.
