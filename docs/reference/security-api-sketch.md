# Security API sketch (setup track, slice 2)

> **PLANNED, NOT IMPLEMENTED.** Nothing on this page exists in the server yet. It is the shape the slice-2 pull requests build to, from
> ADRs [0064](../adr/0064-sessions-and-an-argon2id-password-replace-http-basic.md),
> [0065](../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md),
> [0066](../adr/0066-a-lost-password-is-reset-by-someone-at-the-box.md) and [0067](../adr/0067-the-audit-log.md). When a route is
> built it moves to [api.md](api.md) and `crates/server/data/api-routes.json`, and leaves this page.

## Roles and tags

| Tag | Observer | Controller | Admin |
| --- | --- | --- | --- |
| `read` | yes (status and journal redacted) | yes | yes |
| `debug` | no | yes (not `/api/debug/internal/*`) | yes |
| `session`, `settings`, `moves` | no | yes | yes |
| `destructive` | no | no | yes |
| `security` (new) | no | no | yes |
| `test` | only with `SKYCTL_TEST_ROUTES=1` | same | same |

`min_role` raises a route above its tag: `GET /api/diag`, `GET /api/diag/download`, `GET /files/*path`, `GET`/`POST /api/files/archive`
and `/api/debug/*` need Controller; `GET /api/debug/internal/*path` needs Admin. `public` routes need no credential. While the box has no
password every caller is Admin.

## Credentials

- Cookie `skyctl_session`: `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` only on HTTPS; 30 days sliding with `remember`, else a browser
  session.
- `Authorization: Bearer sk_<role letter>_<random>` (`sk_c_...`, `sk_o_...`): scripts and the MCP server; no `Origin` needed.
- HTTP Basic (any user name, checked against the stored hash): accepted, never asked for, until the release after 0.27.
- A 401 never carries `WWW-Authenticate: Basic`. A 429 carries `retry_after_s`.

## Routes

| Method | Path | Tag | Who | Body → answer |
| --- | --- | --- | --- | --- |
| GET | `/api/hello` | `read`, `public` | anyone | → `{box_id, name, version, api, mode, setup, auth: "open" \| "password"}` |
| POST | `/api/auth/login` | `security`, `public` | anyone, rate limited | `{password, remember}` → cookie, `{role, expires}` |
| POST | `/api/auth/logout` | `security` | the session itself | → 204, cookie cleared |
| GET | `/api/auth/me` | `read` | any authenticated | → `{role, kind: "session" \| "token" \| "basic" \| "open", label}` |
| PUT | `/api/auth/password` | `security`, `public` | open box (first password), admin with `current`, or anyone with a valid `reset_code` | `{new, current?, reset_code?}` → 204; revokes every other session |
| POST | `/api/auth/ws-ticket` | `read` | any authenticated | → `{ticket, expires_in: 30}`, one use, sent as `/api/ws?ticket=` |
| POST | `/api/auth/pairing` | `security` | admin | `{role: "controller" \| "observer", label}` → `{id, code, qr_url, expires_at}` |
| GET | `/api/auth/pairing/:id` | `security` | admin | → `{state: "waiting" \| "used" \| "expired" \| "burned", device?}` |
| DELETE | `/api/auth/pairing/:id` | `security` | admin | → 204 |
| POST | `/api/auth/pair` | `security`, `public` | anyone with the code, rate limited | `{code \| secret, label}` → cookie for a browser, and `{token?, role, box_id}` |
| GET | `/api/auth/sessions` | `security` | admin | → `[{id, kind, label, role, created, last_seen, last_address, current}]`, never a secret |
| DELETE | `/api/auth/sessions/:id` | `security` | admin (not the caller's own) | → 204 |
| POST | `/api/auth/tokens` | `security` | admin | `{label, role: "controller" \| "observer", expires_days?}` → `{id, token}`, the token shown once |
| DELETE | `/api/auth/tokens/:id` | `security` | admin | → 204 |
| GET | `/api/security` | `security` | admin | → `{open_observers: false, allowed_origins: []}` |
| PUT | `/api/security` | `security` | admin | same shape; `open_observers` stays `false` until the fleet work |
| GET | `/api/audit?since=` | `security` | admin | → `{box_id, epoch, head, events: [...], gap, more}` (the journal's shape, ADR 0054) |

`qr_url` is `http://<host>/#pair=<id>.<secret>` (128-bit secret, in the fragment). The 6-digit `code` and the QR secret are one grant: 5
minutes, single use, burned after 5 wrong tries from any address.

## Status additions

- `status.access = {mode: "open" | "password", reminder: bool}`: drives the chip `No password · Set one` and the gear's dot.
- `status.pairing = {id, state}` while an admin's pairing code is waiting, for the live "Phone connected".
- An observer's status leaves out `site` and device serial numbers.

## Audit records (examples)

```json
{"seq": 41, "t": "2026-12-15T21:04:11.322Z", "event": "security.login_failed", "actor": null, "address": "192.168.1.23", "detail": {"count": 6, "window_s": 300}}
{"seq": 42, "t": "2026-12-15T21:05:02.910Z", "event": "request", "actor": {"kind": "session", "id": "s_7Kp2", "label": "iPhone Safari", "role": "controller"}, "address": "192.168.1.23", "detail": {"method": "POST", "path": "/api/mount/goto-sun", "tag": "moves", "request_id": "r_3f9a", "status": 202}}
```

No record holds a password, a hash, a cookie or token value, a pairing secret or code, or a reset code.

## Reset

`sudo skyctl-server --reset-password` prints a code valid 15 minutes, used once through `PUT /api/auth/password {reset_code, new}`. On a Pi,
an empty `skyctl-reset` file in the boot folder resets at the next start (ADR 0066).
