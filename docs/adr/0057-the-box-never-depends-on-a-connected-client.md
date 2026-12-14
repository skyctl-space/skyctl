# 0057. The box never depends on a connected client

- Status: Accepted (simulators, mock sockets and a local WebSocket test only; not run through a real tunnel)
- Date: 2026-12-14
- Refines: [0004](0004-engine-actor-and-transport.md) (one engine thread owns the hardware), [0030](0030-confirm-our-own-stops-never-interfere.md) (the pad lease), [0052](0052-no-device-call-may-block-the-engine-without-a-deadline.md) (the heartbeat), [0054](0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md) (the journal)
- Research: `docs/project/remote-and-security-proposal-2026-12-14.md` (part 1, the gaps to close in the app as it is)

## Context

RustFlare was built for a page on the same Wi-Fi as the box. Reaching it from far away (a tunnel, a phone on a mobile network, a second person
watching) changes what a client is: it connects late, drops without saying so, sends a request twice because the answer was lost, and may be
somewhere else in time. Before any of that gets a password, a role or a wizard (the security stage), the box must already behave as if no client
were guaranteed to be there. This decision writes down the rules the earlier work established and the four things added with it.

## Decision

1. **The engine owns safety.** The engine thread alone touches the hardware (ADR 0004). A handler sends a `Command` and gets an answer; nothing a
   page holds open, and nothing a page fails to send, decides whether the hardware ends up in a hazardous state.
2. **A held control has a lease, never a hope.** A move that the page holds (the slew pad) is sent with `lease_ms`; the engine stops it when the
   lease runs out without a renewal, as a stop of ours (ADR 0030, issue #446). A closed connection does nothing special: the lease is the safety net.
3. **A command's effect never depends on a second request arriving, and a repeated request does not repeat the effect.** A POST, PUT or DELETE
   may carry `Idempotency-Key` (or `X-Request-Id`). The server remembers the answers of the last 256 keys for 10 minutes. A repeated key gets the
   stored answer with `Idempotent-Replay: true` and the command is not run again; the same key with another method, path or body is a 422. The
   first request of a key runs in a task of its own, so a client that gives up does not cancel it and its retry waits for the same run.
   A request without the header runs as it always did. The page sends a fresh key with every POST, PUT and DELETE and, when the network fails (no
   answer at all, not a 4xx or 5xx), sends the call once more with the SAME key; it gives up on a request after 20 s.
4. **Every request has an id, and the journal says which request caused an event.** The id is the header or one the server makes, it is in the
   answer's `X-Request-Id`, and the engine thread keeps it while it handles that command: every journal event raised in that time has
   `request_id` (the reserved field of ADR 0054). Work that goes on after the command has answered (a Go to over many turns) raises events
   without it.
5. **Status is a snapshot plus a journal.** A client that was away reads the snapshot (`/api/status`, the WebSocket) and then the journal from the
   position it holds (ADR 0054). It never has to have been there. The status also says where the box is in time: `server_time_unix_ms` and
   `server_tz` (the IANA zone and the UTC offset now, where the system names them, else null). File and folder names are in the box's local
   time (ADR 0031) and everything inside a file is UTC; a client in another zone needs `server_tz` to turn a name into a moment.
6. **Keep-alive for tunnels.** A tunnel (Cloudflare) cuts a connection that is quiet for 100 to 125 s. The status socket carries a protocol-level
   WebSocket ping every 15 s (`WS_PING_INTERVAL`; `RUSTFLARE_WS_PING_MS` changes it for tests), on top of the status that is sent again every
   second. A browser answers a ping by itself and the page never sees it, so it re-renders nothing. A client that has sent nothing at all (no
   pong, no text) for 3 intervals, 45 s, is dropped, so a dead link does not stay in the list of viewers (the preview is only produced while
   someone watches).
7. **The test routes are off in production.** The routes that exist for the simulators and the browser tests (`POST /api/debug/sim-mount-clock`,
   `POST /api/debug/sim-camera-drop`, `PUT /api/debug/sim-solve-scale`, `PUT /api/debug/sim-solve-delay`, `POST /api/debug/sim-power`) answer 404
   unless the server is started with `RUSTFLARE_TEST_ROUTES=1`. The Playwright configuration sets it; the package, the service unit and a normal
   run do not, and `scripts/smoke.sh` checks that one of them answers 404.

## Not decided here (the security stage)

None of this is security. There is still no authentication beyond the optional Basic password (`RUSTFLARE_PASSWORD`), no roles (the
`welcome` message says `admin` to everyone), no TLS of our own (a tunnel or a reverse proxy terminates it), no audit log (the reserved journal
fields `actor`, `client_id` and `audience` are empty), no observer/controller lock (any client may command), no discovery and no pairing.
An idempotency key is not a secret and proves nothing about who sent the request. These come next, and they build on the ids and the
journal fields added here.

## Alternatives considered

- Resend a tiny status as the keep-alive, only. The status is already sent every second, which is enough for a tunnel, but it depends on the
  page's reading code and on nothing else breaking it; a protocol ping is invisible to the page and does not depend on the content.
- Keys kept for ever or in a file. A retry comes within seconds; ten minutes covers a flapping link and the memory stays small. A restart of
  the server forgets the keys, and a retry that crosses a restart runs again (a Go to twice to the same place is harmless; a recording is
  refused while another runs).
- Put the request id in every `Command`. It touches every call site; a task-local read once in `Handle::call` and a thread-local set around
  `dispatch` give the same result with no change to the handlers.
- Remove the test routes from the build. They are used by the browser tests against the real release binary, so a build flag would need a
  second binary; a run-time opt-in is the smallest change that keeps the tests honest.

## Consequences

A retried call is safe, which lets the page retry a lost request without asking the user. The cost is that the middleware reads the whole body of a
state-changing request that carries a key (at most 16 MB; the answers kept are at most 2 MB) and that a repeated key during the 10 minutes is
answered from memory even if the box has changed since: a client that wants the command run again sends a new key, as the page does for every
click. A tunnel that terminates WebSocket pings itself would hide a dead origin; the 15 s ping is only a proof of the leg we can see.
