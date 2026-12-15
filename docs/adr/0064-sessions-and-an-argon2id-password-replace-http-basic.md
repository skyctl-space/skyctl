# 0064. Sessions and an argon2id password replace HTTP Basic; the box is open until a password is set

- Status: Proposed (nothing is built; the code comes with the setup track, slice 2)
- Date: 2026-12-15
- Refines: [0016](0016-optional-https-and-password.md) (the password), [0057](0057-the-box-never-depends-on-a-connected-client.md) (the security edges it left open)
- Related: [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (roles, pairing), [0066](0066-a-lost-password-is-reset-by-someone-at-the-box.md) (reset), [0067](0067-the-audit-log.md) (audit)

## Context

Today the box has one optional password (`SKYCTL_PASSWORD` in `/etc/default/skyctl`), checked by HTTP Basic in constant time (ADR 0016).
It is kept in plain text, there is no sign-out, no list of who is signed in, no limit on guesses, and a browser shows its own Basic dialog
that a Home Screen app handles badly. A script or the MCP server can only send the one shared password. Slice 2 adds pairing and roles
(ADR 0065) and slice 3 remote access through Tailscale, and both need a credential per device that can be revoked. The box serves plain
HTTP only since 2026-12-14 (ADR 0016 addendum), so whatever is sent at sign-in crosses the LAN in clear.

## Decision

1. **The password is stored as an argon2id hash.** The `argon2` crate (MIT or Apache-2.0), parameters m = 19 MiB, t = 2, p = 1, a fresh
   random salt per password inside the PHC string, no pepper. At least 8 characters, the 20 most common passwords refused, no other rule.
   It lives in `/var/lib/skyctl/auth.json`, mode 0600, owned by `skyctl`, written atomically (a temporary file in the same folder, `fsync`,
   rename). It is never written to `skyctl.json`, which diagnostics bundles copy. A corrupt or unreadable `auth.json` starts the box
   **locked** with a status-bar notice, never open.
2. **Browser sessions.** `POST /api/auth/login {password, remember}` sets the cookie `skyctl_session`: a 256-bit random secret, stored on
   the server only as its SHA-256, `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` only when the request came over HTTPS (the tailnet in
   slice 3). With "Remember this phone" it lasts 30 days, sliding; without, it is a browser-session cookie. The session table keeps role,
   label, created, last seen and last address. Changing the password revokes every other session and every token (see 3).
3. **Bearer tokens for scripts and the MCP server**, in slice 2: `Authorization: Bearer sk_d_<random>`, created by an admin,
   shown once, stored as a SHA-256, with a label, the role Device (never Admin, ADR 0065), an expiry (`expires_days`, default 90), revocable.
   (The letter after `sk_` names the role, so a future role gets its own prefix.) A token works without an `Origin`. A password change
   or a reset (ADR 0066) revokes **all** sessions but the caller's and **all** tokens, made by pairing or by an admin alike: the usual
   reason to change a password is a suspected compromise, and a token minted with a stolen password must not survive it. Before the
   person confirms, the Security page says "Other devices and every token are signed out."
4. **The box is open until a password is set.** With no password everything works as today, on the LAN. The page shows a chip on the
   picture that cannot be dismissed, `No password · Set one` (ADR 0022), the gear's one dot (ADR 0056: security needs attention), and a
   status-bar message that can be. `status.access = {mode: "open" | "password", reminder}`. Remote access refuses to start, and its
   loopback listener refuses every request, while the box is open: a password is required before remote access even when a tailnet
   identity is used (it is also the anchor of the reset, ADR 0066).
5. **With a password**, every route except the `public` ones (sign-in, pairing, `/api/hello`), `/`, `/assets/*` and the page itself needs
   a session, a bearer token, or (one more release) Basic. A 401 never carries `WWW-Authenticate: Basic`, so no browser dialog appears.
   The WebSocket authenticates at the upgrade by the cookie or a `?ticket=` valid 30 s (`POST /api/auth/ws-ticket`). A ticket
   is single use, is redeemed only for `/api/ws` and the live view, and its holder is looked up again when it is redeemed, so a ticket
   taken before a sign-out does not outlive it.
6. **The plain-HTTP truth, said on the page.** On the LAN the password at sign-in and the session cookie travel in clear: anyone on the
   same network who listens can read them. The sign-in field says "Not encrypted on this network. Anyone on it could read the password."
   and the Security page "Not encrypted (HTTP). Use remote access away from home." Tokens, pairing secrets and reset codes never go in a
   URL path or query string (a fragment at most), so they stay out of logs.
7. **Guessing is slowed per source address, and for the box as a whole.** 5 free tries; then a delay that doubles from 1 s up to 60 s;
   20 failures in 10 minutes block the address for 10 minutes (429 with `retry_after_s`). The address is the socket's peer (no forwarded
   header is trusted on the LAN listener); an IPv6 address is keyed by its /64 and an IPv4-mapped one as IPv4, so a client cannot take a
   fresh address for every few guesses. A global failure budget sits above it: when the failures of all addresses in the last 10 minutes
   pass it, every address without a success this run is slowed to a few tries a minute for the box as a whole until the window clears, and
   the status bar raises a notice. Wrong Basic credentials count on the same limiter as sign-ins and pairing codes. Argon2 checks run off the async threads and at most two at a time,
   so guesses cannot starve the box of memory or CPU. JSON bodies are limited to 1 MB.
8. **The idempotency replay of ADR 0057 comes after the check.** The authentication and role middleware sits outside the idempotency
   layer, and the stored answers are keyed by principal, so a replayed `Idempotency-Key` from someone else is never answered from the
   cache.
9. **Migration from Basic.** When `SKYCTL_PASSWORD` is set (it already takes the old name's value, ADR 0059) and `auth.json` has no
   password, the server hashes it into `auth.json` once, writes `security.password_imported` to the audit log (ADR 0067) and shows a
   notice to delete the line from `/etc/default/skyctl`. From then on the variable is ignored: the import writes a marker in the state folder
   and never runs again, not after a reset (ADR 0066) nor after the password is removed, and it applies the password policy (a refused
   password is logged, not imported). HTTP Basic, checked against the stored
   hash, is still accepted (never asked for) for one release after this ships, so a browser's cached credentials and old scripts keep
   working; it stops being accepted in the release after 0.27.

## Alternatives considered

- Keep HTTP Basic. No sign-out, no per-device revocation, the password sent with every request, a browser dialog.
- bcrypt or PBKDF2. argon2id is the current recommendation and resists GPU guessing; the parameters are OWASP's minimum and are measured on a
  Pi 5 (target 50 to 250 ms) before the server step merges.
- Refuse a password over plain HTTP. It would break the easy LAN setup that most owners use; the page says what it costs instead.
- Close the box until a password is set. An existing box would lock its owner out on upgrade, and the first run must work without one.
- JWTs instead of server-side sessions. They cannot be revoked one by one without a table, which then is a session table.

## Consequences

The owner gets sign-out, a device list (ADR 0065) and tokens for scripts. An upgraded box keeps its password and its scripts for one more
release. After a password change, scripts and the MCP server need a new token, and every paired phone pairs again: the price of
making a change of password end every grant made with the old one. What the page and the guide say about plain HTTP must stay true: on a shared or untrusted network the password can be read, and
the answer is remote access over the tailnet (HTTPS), not a certificate on the box. The access store is its own crate (`skyctl-access`, no
engine, no HTTP), so the engine thread never touches it.

## Addendum (2026-12-15): no loopback exemption

The first build of this decision let the box's own tools read from the loopback address without a credential. It was removed before it shipped:
a reverse proxy or a tunnel on the same machine (Caddy, `tailscale serve` pointed at the app by hand, cloudflared) makes ALL remote traffic come
from 127.0.0.1, so an exemption for loopback is an exemption for the whole network. A box with a password asks everyone for it, the machine
itself included. A password set in Settings is not in `/etc/default/skyctl`, so the box's own tools get a credential of their own: at every start the
server writes a read-only token (`read` and `debug` routes, GET only, replaced at every password change) to `<state>/local-read-token`, mode 0600,
readable by root and the service account; `skyctl-diag`, `skyctl-check` and `pi-deploy.sh` read it first. While the box-wide guess pace is spent, a
new device that never signed in cannot sign in or pair (it is told why, and to use a signed-in device or a reset code): the price of a budget for
the whole box. The
box-wide guess pace of decision 7 never holds an address that has signed in during the run, and never holds the reset code (which has its own
per-address schedule), and it does not exempt loopback for the same reason. A bearer token is the only credential that needs no `Origin`; a
cookie or Basic needs the box's own origin (the `Origin` equal to the request's `Host` and scheme).
