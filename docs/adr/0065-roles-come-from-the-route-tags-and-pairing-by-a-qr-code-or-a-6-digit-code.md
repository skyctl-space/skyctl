# 0065. Roles come from the route tags; pairing by a QR code or a 6-digit code

- Status: Proposed (nothing is built; the code comes with the setup track, slice 2)
- Date: 2026-12-15
- Refines: [0027](0027-api-description-and-agents.md) (the safety tags), [0057](0057-the-box-never-depends-on-a-connected-client.md)
- Related: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) (sessions, tokens), [0067](0067-the-audit-log.md) (audit)

## Context

Every route already carries a safety tag in `crates/server/data/api-routes.json` (ADR 0027), and a test fails when a route has none. The
tags in use are `read`, `session`, `settings`, `moves`, `debug`, `destructive` and `test`. One shared password gives everyone everything:
a friend who wants to watch the Sun can also slew the mount or delete the night's recordings. Typing a password or a token on a phone at
the telescope is slow and error-prone. And the status carries data an outside watcher should not get: the site's latitude and longitude
and device serial numbers.

## Decision

1. **Three roles.**

   | Role | Tags it may call | Typical holder |
   | --- | --- | --- |
   | Observer | `read`, with a redacted status and journal | a friend, a club screen |
   | Controller | `read`, `session`, `settings`, `moves`, `debug` | the owner's phone and laptop, a script, the MCP server |
   | Admin | everything: the above plus `destructive` and the new `security` | the owner, signed in with the password |

   `test` routes exist only with `SKYCTL_TEST_ROUTES=1`, whatever the role. While the box is open (ADR 0064) every caller is Admin.
2. **The tag is the authorisation table.** Each route resolves to a minimum role from its tag; an optional `min_role` field raises it
   (never lowers it) for routes that carry data an observer must not see: `GET /api/diag`, `GET /api/diag/download`, `GET /files/*path`,
   `GET`/`POST /api/files/archive` and `/api/debug/*` need Controller, `GET /api/debug/internal/*path` needs Admin. An optional `public`
   field marks the few routes that need no credential (sign-in, pairing, `/api/hello`). A route that resolves to no role fails the build
   (the OpenAPI test), so a route cannot be added without one. The OpenAPI description carries `x-skyctl-role` and `x-skyctl-public`.
3. **A new tag, `security`**, for sign-in, sessions, pairing, devices, tokens, the audit log and remote access. It is Admin-only unless
   `public`. Agents treat it like `destructive` (ask a person).
4. **The server enforces; the page only reflects.** The greying of a control the role may not use (`Only an Admin can change this.`) is a
   courtesy, never the protection. An observer's `/api/status` and WebSocket status leave out the site and device serial numbers (a
   serializer per role), and the journal is filtered by each event's `audience`.
5. **Pairing.** On the box an admin chooses the role first (Controller by default, Observer for "just watching") and a label, then the box
   shows one grant in two forms: a QR code holding `http://<host>/#pair=<id>.<secret>` with a 128-bit secret (in the fragment, so it never
   reaches a server log), and a 6-digit code for typing. The grant lasts 5 minutes, is used once, and is burned after 5 wrong tries from
   any address, on top of the per-address limiter of ADR 0064. `POST /api/auth/pair` turns it into a session cookie for a browser and
   always answers `{token?, role, box_id}`. The code is never written to a log line or the journal.
6. **Pairing grants Controller or Observer only; Admin comes only from the password.** One admin credential is easier to reason about
   and to reset (ADR 0066). Tokens for scripts take Controller or Observer too.
7. **Origins and hosts.** A request whose `Host` is not one of the box's names (its host name, `<name>.local`, the name avahi holds,
   `localhost`), an IP literal, the hotspot address `10.42.0.1`, the tailnet names in slice 3 or a name in `SKYCTL_ALLOWED_HOSTS` is
   refused (DNS rebinding). A state-changing request that carries a cookie must be JSON and carry an `Origin` from that list; `Origin: null`
   is refused. Bearer tokens need no `Origin`. CORS headers are sent only for `/api/hello` and for origins an admin lists in
   `security.allowed_origins`; cookies never go cross-origin.
8. **Devices are listed and revoked.** An admin sees every session and token (label, role, kind, created, last seen, last address; never
   a secret) and signs any out except their own current one.

## Alternatives considered

- A permission per route, edited in the UI. Hundreds of switches nobody reads; the tags already say what a route does.
- Pairing that can grant Admin. A lost phone would then be a lost box.
- A long code only (no 6 digits). A friend without a camera app that opens links could not pair.
- Open observers (watch without a password, for a club screen). Wanted, but after the fleet work (the owner's decision); the
  `security.open_observers` setting is reserved, off.

## Consequences

Adding a route means choosing its tag, and with it its role: the review question "who may call this?" is answered in one file. Two
oddities of today's tags are carried as they are and fixed by `min_role` or a retag in the routes step, not here: `POST /api/diag/collect`
is tagged `moves` and the file and archive downloads are tagged `read`. The UI contract's tag table gains `security`, shown like
`destructive`. Observers cost a second status serializer that must be kept in step as the status grows; a test pins that the site and
serials never reach it.
