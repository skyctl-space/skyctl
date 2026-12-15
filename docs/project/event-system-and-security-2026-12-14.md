# Does the event system need to change for remote use, roles and several boxes?

Status: an answer for the review of the event-journal pull request, 2026-12-14. Local, untracked. Part of [remote-and-security-proposal-2026-12-14.md](remote-and-security-proposal-2026-12-14.md) (section 0 there is this text). The journal PR was **not on disk** when this was written (no branch, no worktree with `event_head`); it is judged against the coordinator's description: a `seq` per event, a server `epoch`, an in-memory ring plus `events.jsonl`, resume by `since`, gap markers, `/api/events?since=`, a WebSocket resume message, and `status.event_head` / `server_time_unix_ms` / `epoch`.

## What exists today (main, dda4adb)

- `Engine::event` (`crates/server/src/engine.rs:6740`) writes `{t, event, detail, exposure_us, gain, capture, guide, mount_tracking}` to `<config dir>/logs/<local day>/events.jsonl` (internal disk, `storage.rs:252`), capped at 20 MB a day, through `asynclog`, which **drops a line when its queue is full** (`asynclog.rs:2-3, 66`). Fine for operations, wrong for an audit trail.
- `/api/ws` (`api.rs:223-245`) sends the **bare `Status` JSON** with no type field, at most every 140 ms, and ignores whatever the client sends except a close. The page (`web/src/api.ts:212-215`) does `setStatus(JSON.parse(e.data))` on **every** message. So any new message type on the same socket, sent unasked, breaks every page already loaded in a browser or saved as a Home Screen app.
- No authentication other than an optional HTTP Basic password for everything (`security.rs:35`, `RUSTFLARE_PASSWORD`); no notion of who sent a command; no request id; no CORS layer (same origin only).
- The status carries things an outside observer should not get: the site's `latitude`/`longitude` (`status.rs:574-578`) and device serial numbers (`status.rs:460, 489`).

## (1) What the remote proposal needs the journal to carry that it will not carry today

| Need (from the proposal) | What the journal must carry | Now or later |
|---|---|---|
| Audit of remote commands ("who did what") | `actor`: `{kind: "local" \| "session" \| "token" \| "system", id: <session or token id, never the secret>, label: "Diego's phone", role}`; `system` for the engine's own decisions (auto-flip, park on disconnect) | field **reserved now**, filled later |
| Retried POST after a time-out must not double-send; the UI matches its click with the result | `request_id` (the `Idempotency-Key`/`X-Request-Id` the client sent) on every event a command caused, and on the command's accepted/refused event | field reserved now, filled later |
| Two clients: "who moved it?", controller vs observer | `client_id` (random per installed page or per token, sent in the WS hello and as a header) | reserved now |
| Observer role must not see admin detail (paths, token labels, IPs, site) | `audience`: the lowest role that may see the event: `observer`, `controller`, `admin`. Default `observer` for today's operational events; security events `admin` | reserved now (default `observer`), filtering later |
| Security events (login failed, password set, token created/revoked, remote exposure on/off, reset by file) must never be dropped or aged out | a **separate audit log** with its own store and retention (see 3); a short, detail-free mirror in the journal (`security.remote_enabled`) so the screen's one stream shows it | later (with auth), but the journal must not claim to be "the" audit trail |
| Push notifications and a fleet dashboard's alert column | `severity`: `debug` / `info` / `notice` / `warn` / `error`, and `class` (`tracking`, `guiding`, `capture`, `mount`, `device`, `storage`, `power`, `security`, `system`) so a dashboard filters without knowing every event name | **severity now** (cheap, and clients key on it); class may wait |
| Several boxes on one dashboard | `box_id` (a random id made at first start, not a serial, not the hostname) in the WS welcome and in `/api/events` responses, **not on every line**; an aggregator adds it when it merges | welcome/response field now; nothing per line |
| Connection semantics (safe on disconnect) | events for `client.connected` / `client.lost` / `lease.expired` / `safe_action` (what the box did when the controller vanished), with actor `system` | later, but they are ordinary events: nothing to fix now |
| Privacy | no IP addresses or user agents in the operational journal (observers read it); the audit log may keep the source address (admin only), with retention | rule now (do not add `ip` to the journal envelope) |

The context fields today's lines carry (`exposure_us`, `gain`, `capture`, `guide`, `mount_tracking`) are fine for observers. `detail` objects that hold file paths or names are fine at `observer` level on a LAN; the observer **link** (a read-only link given to someone outside) is where redaction matters, and it is the status (site, serials) more than the journal that leaks.

## (2) Wire details to fix now, because changing them later breaks clients

1. **Events on the WebSocket are opt-in.** The server sends nothing but today's bare status until the client sends a hello. Old pages never send one, so they keep working. Once a client says hello, every server message is an envelope with a `type`. Shapes:
   ```json
   client → {"type":"hello","proto":2,"client_id":"c_7Hq...","resume":{"epoch":"e_9f3a...","since":1834},"want":["status","events"]}
   server → {"type":"welcome","proto":2,"box_id":"b_k2x...","epoch":"e_9f3a...","head":1840,"server_time_unix_ms":1765700000000,"role":"admin","status_version":1}
   server → {"type":"event","v":1,"seq":1835,"epoch":"e_9f3a...","t":"2026-12-14T21:03:04.512Z","event":"guide_lost","severity":"warn","detail":{...}}
   server → {"type":"gap","epoch":"e_9f3a...","from":1200,"to":1499,"reason":"aged_out"}
   server → {"type":"status","data":{...the Status...}}
   ```
   `role` in the welcome is always `"admin"` until auth exists; reserving it now means a client written today already reads it. A new server without a hello is the old protocol; an old server answers a hello with nothing but bare status, so a new page must detect "first message has no `type`" and fall back (the page can then poll `/api/events` or live without events).
2. **`epoch` is an opaque string**, compared for equality only, never parsed or ordered by clients. It changes whenever `seq` restarts (process start, or a lost journal). Do not make it a number or a start time; an aggregator would be tempted to order by it.
3. **`seq` is per box and per epoch**, one counter for the whole operational journal, not per client, not per class. The audit log gets **its own** sequence space (and its own epoch, which may be persistent).
4. **Only an explicit `gap` message means "you missed something".** Clients must not infer a gap from non-contiguous `seq`. This is the one rule that must be in the protocol before observers exist: role filtering will skip `seq` numbers an observer may not see, and a client that infers gaps would show a permanent "events missing" banner. `reason` is an open enum: `aged_out`, `epoch_changed`, `dropped` (the async writer or ring overflowed), more later; clients treat unknown reasons as `aged_out`.
5. **Resume answers the same way on HTTP and the WebSocket.** `GET /api/events?epoch=E&since=N&limit=500` returns `{"box_id","epoch","head","events":[...],"gap":{...}|null,"more":bool}`. A wrong or old epoch returns `gap` with `reason: "epoch_changed"` and the events from the start of the ring, never an error status (a 4xx would be shown as "server error" by simple clients).
6. **Envelope field names**: keep `event` (today's name in `events.jsonl`, used by `rustflare-diag`, the MCP server and the tests at `engine.rs:10232`), `t` (RFC 3339 UTC with ms, ADR 0031), `detail`. Add `v` (envelope version, 1), `seq`, `epoch`, `severity`, and the reserved optional `actor`, `request_id`, `client_id`, `audience`. Clients ignore unknown fields and unknown event names (write it in `docs/reference/api.md`).
7. **Authenticated resume needs no new message**: authentication happens at the upgrade (a same-origin session cookie; a short-lived one-use `ticket` query parameter for a UI on another origin or a native app), and the hello carries no secret. So the hello shape above survives the auth work unchanged. Do not put a token field in the hello.
8. **Route tag**: `/api/events` must be tagged `read` in `api-routes.json`, not `debug`; once roles exist, `read` is what an observer token gets, and the server filters by `audience`.

## (3) One journal or two

**Two.** The operational journal (ring + `events.jsonl`) is optimised for volume and the capture's safety: it may drop lines under load, it ages out of the ring, it is capped at 20 MB a day, and observers read it. A security/audit log has the opposite requirements: never dropped (written by a writer that blocks the HTTP handler, not the engine; the engine never writes it), never mixed with frame-rate events, kept by age (90 days or 5 MB, whichever is first) on the internal disk (not the removable capture drive), readable by `admin` only (`GET /api/audit?since=`), and it records what the journal must not: the source address, the token id and label, failed logins (aggregated: "12 failed logins from 100.101.x.y in 5 min"). Each audit record gets a one-line, detail-free mirror in the operational journal (`security.*`, `audience: controller`) so the screen's message line and the fleet view see that something happened without leaking detail. Commands tagged `moves`, `destructive` or `settings` that arrive from an authenticated non-local actor are audited too (actor, route, request id, accepted/refused).

## (4) Should the status snapshot carry any of it?

Carry heads and states, never the events:

- now (in the PR): `event_head: {epoch, seq}`, `server_time_unix_ms` (and `epoch` if it is separate from `event_head`, pick one place: inside `event_head`).
- with auth: `box: {id, name}`, `access: {password_set, mode: "open" | "password", remote: {tailscale, cloudflare}, reminder}` (drives the non-dismissible "no password" chip), `audit_head` (admin only), `clients: {count, controller: client_id | null}`, `lease` (the controller's dead-man state).
- **redaction for observers is a status problem**: `site.latitude/longitude` and device serials are in the status today; an observer link gets a status with them removed (a serializer per role), which is easier to build before the status grows further.

## (5) Recommendation for the journal PR

Change before it merges (small, each a few lines, and each would break a client later):

1. Opt-in events on `/api/ws` through the `hello`/`welcome` exchange; until hello, bare status exactly as today. A Playwright or unit test that an old-style client (no hello) still receives bare status.
2. The envelope: `type` on every message after hello; `v`, `seq`, `epoch`, `t`, `event`, `severity`, `detail` on events; the `gap` message shape with `reason`; the rule "only explicit gaps" written in `docs/reference/api.md`.
3. `epoch` opaque string; `seq` per box; `welcome` carries `box_id` (a random id saved in the settings file at first start; it can be added now at no cost) and `role: "admin"`.
4. `/api/events` with the same response shape, tagged `read`, wrong epoch answered with a gap (200), not an error.
5. Reserve, document and test-ignore the optional fields `actor`, `request_id`, `client_id`, `audience` (absent today). Do not add `ip` or user agents.

Add later without breaking anything: filling `actor`/`request_id`/`client_id` (when the request-id and auth work lands), `audience` filtering per role, the separate audit log and `/api/audit`, `class`, push notifications, the fleet aggregator, persistence of `seq` across restarts (would only make epochs change less often).
