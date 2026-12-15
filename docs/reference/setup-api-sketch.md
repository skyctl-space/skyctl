# Setup API sketch (slice 1)

**PLANNED, NOT IMPLEMENTED.** This page is a design sketch for the first-run setup (the setup track, slice 1). None of these routes, keys or
status fields exist yet, and this is not the live API reference: that is [api.md](api.md) and the box's own `/api/openapi.json`. When the code
lands, each route goes into `crates/server/data/api-routes.json` with its tag and this page is replaced by a section of `api.md`.

Decisions behind it: [0060](../adr/0060-a-box-has-a-name-and-a-first-run-setup-kept-on-the-box.md) (name, setup state),
[0061](../adr/0061-a-box-has-a-mode-chosen-once.md) (mode), [0063](../adr/0063-the-box-answers-on-port-80-and-8080-and-has-a-unique-host-name.md)
(ports, host name, discovery), [0062](../adr/0062-the-location-hop.md) (the location hop).

Safety tags are those of `api-routes.json`: `read`, `session`, `settings`, `moves`, `debug`, `destructive`, `test`. Slice 1 adds no tag.

## Settings key

`box` in the settings file, owned by one module (`boxinfo.rs`); `box_id` stays where it is.

```json
{"box": {"name": "Garden scope", "mode": "solar", "setup": {"step": "location", "done_at": null}}}
```

`setup.step` is one of `name`, `mode`, `location`, `password`, `phone`, `done` (the last two are skipped until the security slice).
Migration: a settings file with any key besides `box_id` and no `box` key becomes `step: "done"`, `name` = host name, `mode: "solar"`.

## Status additions (HTTP side, not the engine)

```json
{"box": {"id": "b_...", "name": "Garden scope", "mode": "solar", "mdns_name": "garden-scope.local"},
 "setup": {"step": "location"}}
```

## Routes

| Method | Path | Tag | Notes |
| --- | --- | --- | --- |
| GET | `/api/hello` | `read` | Who is there, no secret, CORS-open |
| GET | `/api/box` | `read` | The box's identity and setup state |
| PUT | `/api/box` | `settings` | Name, mode, setup step |
| PUT | `/api/box/timezone` | `settings` | Time zone from the phone or a list (BUILT) |
| PUT | `/api/box/clock` | `settings` | Set the clock, only when not synchronised (BUILT) |
| PUT | `/api/box/hostname` | `settings` | Rename the network name |
| POST | `/api/site/handshake` | `settings` | Start the location hop (BUILT) |
| POST | `/api/site/handshake/check` | `settings` | Confirm a nonce on return (BUILT) |

### GET /api/hello

Answer: `{box_id, name, version, api: 1, mode, setup: "location", auth: "open", ports: [80, 8080]}`. No site, serial number or address list.

### GET /api/box

Answer: `{box_id, name, mode, setup: {step, done_at}, hostname, addresses: ["http://garden-scope.local/", "http://192.168.1.50/"], ports, version}`.

### PUT /api/box

Request: `{name?, mode?, setup?: {step}}`, any subset. `name` is 1 to 40 characters. `mode` is `solar`; `deepsky` is a 400
`error.box.mode_not_supported_yet`. A mode change is refused (409) while a recording runs. `setup.step` moves only forward or to `done`, and
only to a step whose input exists (400 otherwise). Answer: the same object as `GET /api/box`.

### PUT /api/box/timezone

Request: `{tz: "Europe/Paris"}`. Refused with 409 while a recording runs (names are local, ADR 0031) and 400 for a zone the system does not list.
**Built (PR #503).** Answer: `{tz}` (not `utc_offset_s`); `status.server_tz` follows within a minute. `GET /api/box/time` (read, built) gives the zone, offset, clock and sync state now.

### PUT /api/box/clock

Request: `{unix_ms}`. Allowed only when the system clock is not synchronised (else 409 `error.box.clock_synchronised`) and refused while the
box is tracking, guiding or recording (the Sun model reads the clock). Answer: `{unix_ms}`. **Built (PR #503).**

### PUT /api/box/hostname

Request: `{hostname}` (lower case letters, digits, hyphens, 1 to 63 characters). Refused while recording. Answer: `{hostname, mdns_name}`;
the page reloads at the new name.

### POST /api/site/handshake

Request: empty. Answer: `{nonce, expires_in: 600, return_urls: ["http://garden-scope.local/", "http://192.168.1.50/"]}`. The nonce is in
memory only, single use, valid 10 minutes. **Built (PR #503).** Also at most 16 live nonces; the answer is not cached.

### POST /api/site/handshake/check

Request: `{nonce}`. Answer: `{ok: true}` once, then `{ok: false}`; an unknown or expired nonce is `{ok: false}` and a 200, not an error that
tells a prober anything. Applying the position is a separate, existing call: `PUT /api/site`. **Built (PR #503).**

## Not in slice 1

Password, sessions, roles, pairing, tokens and Tailscale are later slices and are not sketched here. `PUT /api/profile` and `PUT /api/site`
are existing routes that the wizard calls unchanged.
