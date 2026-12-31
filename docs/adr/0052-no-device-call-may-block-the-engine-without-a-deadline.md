# 0052. No device call may block the engine without a deadline, and a stalled engine says so

- Status: Accepted (pty pairs, mock ports and mocked statuses only; not run with a real adapter that vanishes mid-command)
- Date: 2026-12-14
- Refines: [0004](0004-engine-actor-and-transport.md) (one engine thread owns the hardware), [0030](0030-confirm-our-own-stops-never-interfere.md)
- Issue: #427

## Context

A Gemini flat cover on a CH341 USB serial adapter dropped off the bus in the middle of `POST /api/flat-cover/cap`. The command never answered, the engine thread slept in the kernel (almost certainly in the write to the vanished port), the frame counter stopped, and `/api/status` went on serving the last values, so the page looked fine. Nothing was logged. Only a restart ended it. The same panel unplugged while idle, a few hours before, was handled well: the next read failed, the engine said "stopped answering" and reconnected by itself.

The engine thread owns every device (ADR 0004), so one device call that does not return is every device not answering, a recording included.

## Decision

1. **A call to a device from the engine thread has a deadline.** A driver whose transport can give one gets it from the kernel or the library, and the deadline surfaces as the driver's normal error, which the engine already turns into a notice ("The flat cover (...) stopped answering (...). It is reconnected by itself when it is back.") and a reconnect.
2. **Serial ports** (every ZWO, iOptron, OnStep and Sky-Watcher mount, the Gemini focuser and the Gemini flat cover) are opened only through `rustflare_core::serial::open`. `serialport` clears `O_NONBLOCK` after it opens a port, so its write, which polls for room with the port's timeout and then writes, is a blocking write in the kernel, and a write to an adapter that has vanished can sleep without end. `open` keeps the descriptor non-blocking: a read or a write waits at most the port's timeout and then fails with `TimedOut` or `WouldBlock`. The drivers' `write_all`/`read` errors were already `Error::Mount`/`Focuser`/`Cover`, so the existing handling applies. Nothing calls `flush` (`tcdrain`) on these ports, and nothing may: it has no deadline of its own.
3. **The engine has a heartbeat** (`crates/server/src/heartbeat.rs`). The engine stamps it on every turn of its loop and on every publish. `/api/status` and the WebSocket are answered by the HTTP side, which reads the heartbeat itself and sets `engine_stalled_s` (seconds, or null) when the last stamp is more than 5 s old; it needs no engine thread, which is the point. The WebSocket looks once a second and sends while stalled, so the page counts the seconds. The first sighting of a stall is one `error` log line (a task in `main` looks every 2 s, so it is written even with no page open); when the engine turns again after more than 5 s it writes one `warn` line and the event `engine_stalled` with the length.
4. **The page says it** in the status bar (the reserved line, not a layout shift, [ADR 0022](0022-fixed-view-and-overlay-chips.md)): "The engine has not answered for N s: the last values below are old". It has no Dismiss: it is true until the engine turns, and it is the reason every other value is old. There is no restart action: the owner decides, and a restart during a recording is the owner's call.

## What still can block, and why it is left (the exceptions)

Each is a call the engine makes on a library or an OS that has no deadline to give. The heartbeat is what makes them visible; none of them can be bounded without a thread per call that would be abandoned (a leaked thread holding a device handle the engine then cannot reopen), which is not cheap or safe enough to add without a device to test on.

| Where | Why no deadline |
|---|---|
| Camera SDK calls (ZWO `libASICamera2`, Player One, ToupTek): `capture`, controls, open and close | Vendor libraries; exposures wait in slices of a second, but a hang inside the library is not interruptible. |
| Filter wheel (ZWO EFW, ToupTek, Player One), rotator (ZWO CAA) and EAF focuser | Vendor SDK calls, the same. |
| Closing a serial port (the drop of the port) | The kernel's `close` on a tty can wait for the output to drain (`closing_wait`). A port that vanished usually fails it at once; not tested. |
| Bluetooth mounts (`crates/mount/src/ble`) | Not a kernel port: BlueZ over D-Bus with a method timeout (`CALL_TIMEOUT`) and a read timeout on every exchange, a 4 s deadline for the opener. Already bounded. |
| The capture drive (writes by the recorder's own thread) | Not the engine thread: a stuck drive stops the recorder's queue, which the app reports as a lost drive (`usb_trouble`). |

A new driver follows the rule: open a serial port through `rustflare_core::serial`, give it a timeout, and never call a function that has none from the engine. A call that cannot be bounded goes in the table above.

## Not done on purpose

- No watchdog that restarts the engine or the process. A restart can end a recording; whether to do it is the owner's.
- No abandoned-thread wrapper around the vendor calls (see above).
- A read that gets a byte every few hundred milliseconds for ever is still bounded only per byte; no device does that, and the drivers' answers have a length limit.

## Addendum (Proposed, 2026-12-17): a move of ours is written down before it starts

"No watchdog that restarts the engine" above stays the rule for solar and attended use. If a restart is ever allowed (deep-sky mode, an unattended sequence: the owner's choice of 2026-12-14), the mount must be safe first, and ADR 0030 says to send nothing to a mount that moves with nothing of ours active, which a restart makes true of a move we started. So, as built in PR 28 (`engine/intent.rs`):

- A move of ours is written to `motion-intent.json` in the box's own state folder BEFORE its command is sent, by a small writer thread (the engine never waits for the disk; a write that has not landed or failed is "unknown", said once as `motion_intent_write_failed`). A kill in the few milliseconds before the write lands is not covered.
- The record is cleared when OUR STOP IS SENT (the stop's confirmation stays ADR 0030's separate mechanism), and, for a bounded move, when the mount has finished.
- At the first mount a start-up takes over, a CONTINUOUS record (the pad) of the same mount means the move was ours: our stop is sent and confirmed inside ADR 0030's window (`motion_intent_recovered`). No record, or a record of another mount, changes nothing: "not ours, send nothing" stands.
- BOUNDED moves (Go to, its second look, the flip and its search steps, Home, Search home) are written and cleared the same way, but a start-up that finds one only reports it (`motion_intent_bounded_found`). Watching it to its expected end and then stopping a mount that someone may have taken over meanwhile bends ADR 0030; it needs its own decision and a window, and is a later pull request.

## Addendum (Not accepted, 2026-12-31; proposed 2026-12-17): what a start-up does to a bounded move

The addendum above leaves one thing open: a start-up that finds the record of a BOUNDED move (a Go to, the second look of a Go to to a planet or the Moon, the flip and the steps of its search, Home, Search home; `motion_intent_bounded_found`). Today it only reports it and sends nothing. The plan's first idea, "watch it to its expected end plus 30 s, then stop it", sends a stop minutes after a restart to a mount that someone may have taken over meanwhile (a hand controller, ASIAIR): that bends ADR 0030's rule "a mount that moves with nothing of ours active gets nothing sent". This addendum gives that bend a window, so it is decided and bounded instead of open-ended. Proposed for the owner; nothing is built (issue #662).

**The rule proposed.**

1. **A bounded move has a latest end.** The engine already gives up on each: a Go to after 300 s, the flip after 1500 s, Home 60 s and Search home 120 s (the pad window each sets). The record keeps the time it was written (`since_unix`) and its kind; the latest end is `since + limit`, and the stop window is `since + limit + 30 s`.
2. **A start-up after the stop window sends nothing.** The move is over whatever it was, and a mount that moves later is not ours: the record is cleared and `motion_intent_bounded_found` says it was stale. This is what keeps the bend bounded: a record can never stop a mount more than `limit + 30 s` after the move began.
3. **A start-up inside the window of the same mount watches, then stops, and only a mount that is still moving.** If the mount reports `slewing` at the end of the move's own limit (`since + limit`), the move is taken to be ours (it has run longer than the engine ever lets one run) and our stop is sent and confirmed as ADR 0030 says (`motion_intent_recovered`, kind recorded). If the mount is not slewing, the record is cleared and nothing is sent. If it stops by itself earlier, the same.
4. **Attended use does not change.** In solar and attended use the engine does not restart by itself (above), so only a crash or a kill reaches this rule; the owner may prefer to send nothing there. The proposal is therefore to ENABLE the rule only for a restart the engine's own watchdog makes while an unattended sequence runs (the deep-sky mode of the owner's choice of 2026-12-14), and to keep "report and send nothing" otherwise. A setting would carry the choice; its default is "send nothing".

**What it costs.** A move someone else started within the window (a hand controller that slews right after a restart) can be stopped once, at the end of the window, if it is still running then; nothing later. A stop sent to a mount that has already stopped does nothing. The first mount that is taken over after a start decides; a mount of another model is never touched (the record names it).

**Decide before building:** whether a stop at the end of the window is acceptable at all for attended use (rule 4); the margin (30 s) and whether the limits above are the right ones; whether Home and Search home belong in the rule (a stop during a search for home may leave the mount away from its sensor). Tests, when built: simulated kills during a Go to and a flip with the start-up inside and after the window, a mount that moves because a person moves it (it is stopped only inside the window and only once), and a mount that stopped by itself.

**Not accepted (owner, 2026-12-31).** A start-up that finds the record of a bounded move keeps reporting it (`motion_intent_bounded_found`) and sends nothing, in every mode: ADR 0030's rule that a mount moving with nothing of ours active gets nothing sent stays whole. Issue #662 is closed as won't do. The text above is kept as the record of what was weighed.
