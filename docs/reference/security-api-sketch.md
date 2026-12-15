# Security API sketch (setup track, slice 2)

> **PLANNED, NOT IMPLEMENTED.** Nothing on this page exists in the server yet. It is the shape the slice-2 pull requests build to, from
> ADRs [0064](../adr/0064-sessions-and-an-argon2id-password-replace-http-basic.md),
> [0065](../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md),
> [0066](../adr/0066-a-lost-password-is-reset-by-someone-at-the-box.md) and [0067](../adr/0067-the-audit-log.md). When a route is
> built it moves to [api.md](api.md) and `crates/server/data/api-routes.json`, and leaves this page.

## Roles and tags

Two roles: `admin` (signed in with the password) and `device` (a paired device or a script token).

| Tag | `device` | `admin` |
| --- | --- | --- |
| `read`, `debug`, `session`, `settings`, `moves`, `destructive` | yes | yes |
| `security` (new) | no | yes |
| `test` | only with `SKYCTL_TEST_ROUTES=1` | same |

The server keeps a role enum and a tag-to-minimum-role table; a route that resolves to no role fails the build. `public` routes need no
credential. While the box has no password every caller is `admin`. Every role gets the same status and journal (no redaction). An
observer role is deferred to the fleet work (ADR 0065): it would be a new enum value and a table change.

## Credentials

- Cookie `skyctl_session`: `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` only on HTTPS; 30 days sliding with `remember`, else a browser
  session.
- `Authorization: Bearer sk_d_<random>` (role `device`, never `admin`): scripts and the MCP server; no `Origin` needed.
- HTTP Basic (any user name, checked against the stored hash): accepted, never asked for, until the release after 0.27.
- A 401 never carries `WWW-Authenticate: Basic`. A 429 carries `retry_after_s`.

## Routes

| Method | Path | Tag | Who | Body → answer |
| --- | --- | --- | --- | --- |
| GET | `/api/hello` | `read`, `public` | anyone | → `{box_id, name, version, api, mode, setup, auth: "open" \| "password"}` |
| POST | `/api/auth/login` | `security`, `public` | anyone, rate limited | `{password, remember}` → cookie, `{role, expires}` |
| POST | `/api/auth/logout` | `security` | the session itself | → 204, cookie cleared |
| GET | `/api/auth/me` | `read` | any authenticated | → `{role, kind: "session" \| "token" \| "basic" \| "open", label}` |
| PUT | `/api/auth/password` | `security`, `public` | open box (first password), admin with `current`, or anyone with a valid `reset_code` | `{new, current?, reset_code?}` → 204; revokes every other session and every token (pairing-made and admin-made); a reset code is consumed only once the new password is stored |
| POST | `/api/auth/ws-ticket` | `read` | any authenticated | → `{ticket, expires_in: 30}`, single use, only for `/api/ws` and the live view, the holder checked again at redeem |
| POST | `/api/auth/pairing` | `security` | admin | `{label}` → `{id, code, qr_url, expires_at}`; the grant is always `device` |
| GET | `/api/auth/pairing/:id` | `security` | admin | → `{state: "waiting" \| "used" \| "expired", code_closed, device?}` |
| DELETE | `/api/auth/pairing/:id` | `security` | admin | → 204 |
| POST | `/api/auth/pair` | `security`, `public` | anyone with the code, rate limited | `{code \| secret, label}` → cookie for a browser, and `{token?, role, box_id}` |
| GET | `/api/auth/sessions` | `security` | admin | → `[{id, kind, label, role, created, last_seen, last_address, current}]`, never a secret |
| DELETE | `/api/auth/sessions/:id` | `security` | admin (not the caller's own) | → 204 |
| POST | `/api/auth/tokens` | `security` | admin | `{label, expires_days?}` → `{id, token, role: "device"}`, the token shown once |
| DELETE | `/api/auth/tokens/:id` | `security` | admin | → 204 |
| GET | `/api/security` | `security` | admin | → `{allowed_origins: []}` |
| PUT | `/api/security` | `security` | admin | same shape |
| GET | `/api/audit?since=` | `security` | admin | → `{box_id, epoch, head, events: [...], gap, more}` (the journal's shape, ADR 0054) |

`qr_url` is `http://<host>/#pair=<id>.<secret>` (128-bit secret, in the fragment). The 6-digit `code` and the QR secret are one grant: 5
minutes, single use. Separate counters: 5 wrong codes close the code only (`code_closed: true` in the pairing state), the QR secret stays
valid until used or expired. Every token, made by pairing or by an admin (`expires_days`, default 90), is listed with the devices, expires, and is
revoked by a password change or a reset, like every session but the caller's. Scripts and the MCP server need a new token afterwards.

Origin rule: a state-changing request with a cookie or Basic must carry an `Origin` equal to its own scheme and `Host` (host and port), or
one in `allowed_origins`; bearer tokens are exempt. The guess limiter keys IPv6 by /64, has a global failure budget, and counts sign-in,
Basic and pairing-code failures together.

## Status additions

- `status.access = {mode: "open" | "password", reminder: bool}`: drives the chip `No password · Set one` and the gear's dot. The same
  for every role; the caller's own role comes from `GET /api/auth/me` (a `device` sees the Security page greyed with
  `Only an Admin can change this.`, the only per-role greying).
- `status.pairing = {id, state}` while an admin's pairing code is waiting, for the live "Phone connected".

## Audit records (examples)

```json
{"seq": 41, "t": "2026-12-15T21:04:11.322Z", "event": "security.login_failed", "actor": null, "address": "192.168.1.23", "detail": {"count": 6, "window_s": 300}}
{"seq": 42, "t": "2026-12-15T21:05:02.910Z", "event": "request", "actor": {"kind": "session", "id": "s_7Kp2", "label": "iPhone Safari", "role": "device"}, "address": "192.168.1.23", "detail": {"method": "POST", "path": "/api/mount/goto-sun", "tag": "moves", "request_id": "r_3f9a", "status": 202}}
```

No record holds a password, a hash, a cookie or token value, a pairing secret or code, or a reset code.

## Reset

`sudo skyctl-server --reset-password` prints a code valid 15 minutes, used once through `PUT /api/auth/password {reset_code, new}`. On a Pi,
an empty `skyctl-reset` file in the boot folder resets at the next start (ADR 0066).
