# 0030. Confirm our own stops, never interfere with another controller

- Status: Accepted. On the real HAE69C (night of 2026-12-23, local) the confirmation ran for about 80 slew pad stops at 8x, none needed a resend; the resend, a STOP during a Go to and a lost cable are still unchecked ([the note](../reference/ioptron-hae69c-stop-behaviour.md#on-the-real-mount-night-of-2026-12-23-local))
- Date: 2026-12-07

## Context

An iOptron HAE69C answers most commands in 300 to 600 ms, a pulse cut short by a stop moved the picture four times too far, and the owner reports slews that do not stop under ASIAIR. Whether the firmware drops a command that arrives while it is busy is a hypothesis, not a fact ([the measurements](../reference/ioptron-hae69c-stop-behaviour.md)). The same mount is sometimes driven by a hand controller, ASIAIR or the iOptron app while RustFlare is connected.

## Decision

1. After a stop that RustFlare itself sent (Stop, the release of the slew pad), the engine reads the mount's slewing state and, if it still slews, sends `:Q#` again, at most 3 times, at least 700 ms apart. It logs `mount_stop_confirmed` (with the stop-to-halt latency), `mount_stop_retry`, `mount_stop_unconfirmed` (plus a warning notice) in `events.jsonl`.
2. This happens only in a 5 s window after our own stop. A mount that moves with nothing of ours active gets no command from us; it is logged as `mount_moving_not_ours` at most once a minute, with no notice.
3. The `Mount` trait gets one optional method (`stop_again`, default `stop`).

## Addendum 2026-12-14: a lease for a lost release (issue #446)

The confirmation covers a stop that was sent and not obeyed; a release that never arrives (a dropped tunnel, a phone that locks while the finger is down) is a different gap. `POST /api/mount/slew` therefore takes an optional `lease_ms`: the page renews it every 300 ms while a button is held and the engine stops the axis when no renewal comes within the lease (1 s from the page). The expiry is a stop of ours exactly like the release: the same zero-speed command, the same confirmation through the stop watch (only when the pad moves nothing else), with a notice and the event `pad_lease_expired`. The confirmation window and the "not ours" rule are unchanged, and a lease never sends anything for a Go to, a flip, a pulse or a calibration. A request without a lease behaves as before. A renewal sent with `renew: true` can only extend a running lease of that axis at that speed and otherwise answers `{"renewed": false}` and sends nothing, so a renewal that arrives late (after a release, STOP or an expiry) can never start a move. See [the API](../reference/api.md).

## Alternatives considered

- Send every stop several times blindly: a command sent while the mount is busy may be the one that is dropped, and it would also stop moves that are not ours.
- Stop any slewing the mount reports: interferes with a hand controller or another app; rejected.
- Do nothing until the hypothesis is proven: the cost of a stop that does not take is a mount that runs into its limits; a bounded, logged retry costs nothing when it is not needed.

## Consequences

The real mount's behaviour is finally measured by the latency in every stop event. The window and the "not ours" rule are the safety of this feature and must stay. If the real mount never needs a retry, the code stays as a harmless check.
