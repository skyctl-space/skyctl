# 0065. Roles come from the route tags; pairing by a QR code or a 6-digit code

- Status: Accepted (built; simulators and unit tests only)
- Date: 2026-12-15
- Refines: [0027](0027-api-description-and-agents.md) (the safety tags), [0057](0057-the-box-never-depends-on-a-connected-client.md)
- Related: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) (sessions, tokens), [0067](0067-the-audit-log.md) (audit)

## Context

Every route already carries a safety tag in `crates/server/data/api-routes.json` (ADR 0027), and a test fails when a route has none. The
tags in use are `read`, `session`, `settings`, `moves`, `debug`, `destructive` and `test`. With one shared password, every phone and script
that uses the box holds the one credential that can also change or remove that password, and nothing can be revoked one device at a time.
Typing a password or a token on a phone at the telescope is slow and error-prone.

## Decision

1. **Two roles.**

   | Role | Tags it may call | Who holds it |
   | --- | --- | --- |
   | Device | `read`, `session`, `settings`, `moves`, `debug`, `destructive` | a paired phone or computer, a script or the MCP server with a token |
   | Admin | everything: the above plus the new `security` | whoever signs in with the password |

   `test` routes exist only with `SKYCTL_TEST_ROUTES=1`, whatever the role. While the box is open (ADR 0064) every caller is Admin.
2. **The tag is the authorisation table.** The server holds a role enum and a table from tag to minimum role; each route resolves to a
   minimum role through its tag. An optional `public` field marks the few routes that need no credential (sign-in, pairing, `/api/hello`).
   A route that resolves to no role fails the build (the OpenAPI test), so a route cannot be added without one. The OpenAPI description
   carries `x-skyctl-role` and `x-skyctl-public`. Every role sees the same status and journal; nothing is redacted per role.
3. **A new tag, `security`**, Admin only unless `public`: setting, changing or removing the password, making pairing codes, the list of
   devices and signing them out, tokens, the audit log, the security settings and, in slice 3, remote access. Agents treat it like
   `destructive` (ask a person).
4. **The server enforces; the page only reflects.** The only screen that changes with the role is the Security page, which a Device sees
   greyed with `Only an Admin can change this.` and a way to sign in with the password. The greying is a courtesy, never the protection.
5. **Pairing.** On the box an admin gives the device a label, then the box shows one grant in two forms: a QR code holding
   `http://<host>/#pair=<id>.<secret>` with a 128-bit secret (in the fragment, so it never reaches a server log), and a 6-digit code for
   typing. The grant lasts 5 minutes and is used once. The two forms keep separate counters: 5 wrong 6-digit codes close the code only,
   and the 128-bit QR secret stays valid until it is used or expires, so a stranger typing wrong codes cannot cancel the owner's QR; the
   per-address limiter of ADR 0064 applies on top. `POST /api/auth/pair` turns it into a session cookie for a browser and always answers
   `{token?, role, box_id}`. A token made by pairing is listed with the devices, revocable, expires (30 days; a key made for another box's page only watches and its 30 days start again at each use, [ADR 0093](0093-a-fleet-of-independent-boxes-seen-from-one-page.md)) and is
   revoked by a password change, like every session and every token (ADR 0064). The code and the secret are never written to a log line or the journal.
6. **Pairing and tokens grant Device only; Admin comes only from the password.** One admin credential is easier to reason about and to
   reset (ADR 0066): a lost phone or a leaked script token can be signed out, and can never lock the owner out or change the password.
7. **Origins and hosts.** A request whose `Host` is not one of the box's names (its host name, `<name>.local`, the name avahi holds,
   `localhost`), an IP literal, the hotspot address `10.42.0.1`, the tailnet names in slice 3 or a name in `SKYCTL_ALLOWED_HOSTS` is
   refused (DNS rebinding). A state-changing request that carries a cookie or Basic credentials must carry an `Origin` equal to the
   request's own origin (its scheme, and the `Host` header's host and port, case ignored, default ports normalised) or one an admin listed
   in `security.allowed_origins`; anything else is refused, `Origin: null` included. Being an IP literal, `localhost` or another port of
   the box does not make an origin acceptable. Bearer tokens are exempt (a browser never sends them by itself). CORS headers are sent only for `/api/hello` and for origins an admin lists in
   `security.allowed_origins`; cookies never go cross-origin.
8. **Devices are listed and revoked.** An admin sees every session and token (label, role, kind, created, last seen, last address; never
   a secret) and signs any out except their own current one.

## Accepted risks

- **An open box belongs to whoever sets the first password.** Until then every device on the network is an admin, and any of them can set
  the password before the owner does; the owner then resets at the box (ADR 0066). The undismissable chip is the only defence.
- **Plain HTTP exposes the password, the cookie and the codes on the LAN.** At sign-in (and with every request under Basic while it is
  accepted) the password, the session cookie, tokens, the pairing code and the QR secret cross the network in clear; anyone who can listen
  becomes an admin or a device without guessing. Hashing and rate limits do not change that. The page says so (ADR 0064); away from home
  the answer is remote access over HTTPS.
- **A paired device is nearly an admin.** By design it drives the mount, changes every setting, deletes recordings and arms the
  power-off; admin adds only the `security` routes. A pairing code or a token goes only to someone you would hand the telescope to,
  an AI agent with the MCP server included.

## Alternatives considered

- Three roles now (an Observer that may only read, with a status without the site and serial numbers). It needs a second status serializer,
  a filtered journal and per-role greying across the screen, for a use (a friend or a club screen watching) that belongs with the fleet
  work. Deferred, not rejected (see Consequences).
- A permission per route, edited in the UI. Hundreds of switches nobody reads; the tags already say what a route does.
- Pairing or tokens that can grant Admin. A lost phone or a leaked token would then be a lost box.
- A long code only (no 6 digits). A friend without a camera app that opens links could not pair.

## Consequences

Adding a route means choosing its tag, and with it its role: the review question "who may call this?" is answered in one file. A paired
device can do everything at the telescope, including deleting files, which matches how the owner's own phone is used; only the security
settings need the password. A password change or a reset signs out every device and revokes every token: scripts and the MCP server need
a new token afterwards, and the Security page says "Other devices and every token are signed out." before the person confirms.
**Observers are deferred to the fleet work**: the role enum, the tag-to-minimum-role table, the `security` tag
and the build failure for a route with no role stay, so an observer role (and the "watch without a password" switch for clubs) can return
as a new enum value, a table change and a per-route raise, with the redacted status it needs. The UI contract's tag table gains
`security`, shown like `destructive`.

## Addendum (2026-12-15): no loopback principal

The route table knows no "this box itself" caller: there is no role for a request from 127.0.0.1 (see the addendum of
[0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md)). It is an admin on an open box, and with a password it is a caller with no
credential until it sends one.
