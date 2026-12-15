# Remote use, discovery and security: what to build on today's app (2026-12-14)

Status: research and design for the owner. Local and untracked on purpose; nothing here is decided. It answers two of the owner's notes in [deep-sky-idea-2026-12-14.md](deep-sky-idea-2026-12-14.md) ("Front end shipped alone, backend over a tunnel" and "Several scopes at once"). It assumes the event journal PR (`seq`, `epoch`, `since`, gap markers, `/api/events`) exists. Measurements were taken on a release build on the simulators on this Mac (port 18777, data under `.local/remote-measure/`). Nothing ran on the Pi, nothing is committed, and no tracked file was edited. Quotes such as `api.rs:223` point at `main` at dda4adb.

## 0. The short version

1. **The app is not yet safe on a link that drops.** A pad press (`POST /api/mount/slew` with a speed that is not 0) moves the mount until a speed-0 request arrives. Nothing on the server stops it if that request is lost (`engine.rs:3282` only sets a 3600 s marker). Over a tunnel that drops, the mount runs on. A dead-man lease on held motions is the first thing to build. It can be tested on the simulators today.
2. **The status push is too heavy for a remote link.** With a camera open each client gets about 6 messages a second of about 9.7 KB: **58 KB/s, about 200 MB an hour per client**, idle or recording. A merge-patch delta cuts this to 9 to 10 KB/s, and deflate on top to about 3 to 4 KB/s. The live view adds about 165 KB/s (about 11 fps of about 15 KB JPEGs); `?fps=2` brings it to 29 KB/s.
3. **A password and HTTPS already exist, but they are expert-only.** HTTP Basic auth uses `RUSTFLARE_PASSWORD` set in `/etc/default/rustflare`. HTTPS uses a private CA made by `sudo rustflare-tls`. There are no roles, no tokens, no sessions, no request ids, no fetch time-outs, no CORS, and no service worker. The bundled MCP server already refuses a non-local Pi without a password.
4. **Discovery:** publish DNS-SD (`_rustflare._tcp`, `_http._tcp`) through **avahi's D-Bus API** (no root needed, dynamic TXT). Use the `mdns-sd` crate (MIT/Apache-2.0) only where there is no avahi. Ports: 80 with `CAP_NET_BIND_SERVICE`, falling back to 8080, and **keep 8080 open** for existing bookmarks.
5. **TLS:** plain HTTP on the LAN by default, the existing private CA as an option, and the **tunnels provide real HTTPS**: Tailscale's `ts.net` certificate, Cloudflare's edge. Do not build our own certificate relay.
6. **Security:** "open until a password is set" with a chip that cannot be dismissed. Auth becomes mandatory as soon as any remote access is switched on. **Tunnels arrive on a separate loopback listener that always requires auth**, because cloudflared and `tailscale serve` both connect from 127.0.0.1. The roles are observer, controller and admin, mapped onto the safety tags that exist already. Browsers use a cookie session, scripts and MCP use bearer tokens, and the WebSocket uses a one-use ticket when the page is on another origin. Passwords are hashed with argon2id. A lost password is reset with a file on the boot partition or `sudo rustflare-server --reset-password`.
7. **Cloudflare's free plan and the live view:** Cloudflare's own video policy says Tunnel traffic on Free, Pro and Business plans falls under its video and large-file terms. Over Cloudflare the live view should therefore default to stills at a low rate, with a stated risk. Tailscale has no such limit.
8. **Effort:** about 7 to 9 person-weeks; the first 2.5 to 3.5 (section 3) are testable on the simulators now.

## 1. Does the event system need to change for this setup?

Yes, in small ways that must be fixed before the journal PR merges. The full answer is in [event-system-and-security-2026-12-14.md](event-system-and-security-2026-12-14.md). In brief:

- **Today** `/api/ws` sends a bare Status with no type field (`api.rs:227-244`), and the page parses every message as a Status (`web/src/api.ts:214`). So **events on the WebSocket must be opt-in through a `hello`/`welcome` exchange**, and only messages after the hello carry a `type` (`status`, `event`, `gap`, `welcome`).
- **Fix now:**
  - `epoch` is an opaque string, and `seq` is counted per box and per epoch.
  - **Only an explicit `gap` message means events were missed** (role filtering will skip `seq` numbers).
  - A wrong epoch gets a 200 answer with a `gap`, not an error.
  - Authentication happens at the upgrade (cookie or ticket), so the hello carries no secret.
  - `/api/events` is tagged `read`.
  - The welcome carries `box_id` and `role`.
  - Reserve the optional fields `actor`, `request_id`, `client_id` and `audience`, and add `severity`.
  - No IP addresses in the journal.
- **Use two logs:** the operational journal (it may drop lines, ages out, observers can read it) and a separate audit log (never dropped, admin only, kept on the internal disk for 90 days).
- **The status carries the journal's heads, never its events.** Hiding details from observers is a status problem: the site coordinates and device serials are in the status today (`status.rs:574-578, 460, 489`).
- **Later, without breaking anything:** filling `actor` and `request_id`, filtering by audience, the audit log itself, push notifications, the fleet aggregator.

## 2. Today's reality, from the code

| Topic | What the code does | Where |
|---|---|---|
| Listening | plain HTTP `0.0.0.0:8080` (`RUSTFLARE_BIND`); HTTPS on `0.0.0.0:8443` when `tls/server.crt`+`server.key` exist, plain HTTP then serves only the CA and a landing page that redirects | `main.rs:54-71, 117-138`, `security.rs:63-87` |
| Certificates | `rustflare-tls`: a private "RustFlare local CA" (10 years) and a server certificate for 800 days (iOS refuses more than 825), SAN = hostname, `.local`, `astropi.local`, every IP | `packaging/rustflare-tls` |
| Password | `RUSTFLARE_PASSWORD` (env or `--password`), HTTP Basic, any user name, constant-time compare; the CA download is public; the browser caches Basic credentials, which `<img>` MJPEG and the WebSocket then reuse | `security.rs:1-48`, `main.rs:107-112`, `rustflare.default` |
| Sessions, tokens, roles, CSRF, CORS | none; `api()` uses same-origin relative URLs with **no time-out** and no request id | `web/src/api.ts:192-201` |
| WebSocket | `/api/ws`: full Status on each change, at least 140 ms apart; client reconnects after 1 s; no ping, no auth beyond Basic | `api.rs:223-245`, `web/src/api.ts:203-229` |
| Live view | MJPEG `/stream.mjpg`, `?fps=N` (0.5 to 30) per viewer; JPEG quality 75, width at most 1280 (`preview.rs:9, 165, 220`); nothing is encoded when no one watches (`preview.rs:59-91`); `/snapshot.jpg` | `api.rs:642-671` |
| Downloads | `/files/*path` through `ServeDir`: **Range works** (measured `206`, `accept-ranges: bytes`, `last-modified`; no ETag); a folder is a two-step tar (`POST /api/files/archive` plans and returns a token valid 10 min, `GET ...?token=` streams; not resumable) | `api.rs:674`, `browse.rs:455-457` |
| Discovery | none in the app; docs rely on the OS's `avahi-daemon` and the Imager host name (`astropi.local`); Android users are told to use the IP | `docs/guide/install.md:30, 60`, `phone-setup.md:54` |
| Field network | `rustflare-hotspot` (NetworkManager AP, 10.42.0.1, auto-revert after 30 min) | `packaging/rustflare-hotspot` |
| Power and privilege | the postinst writes polkit rules for power-off, the stacker and diagnostics | `packaging/postinst:28-67` |
| Safety tags | 160 routes: read 37, session 47, settings 40, moves 20, debug 7, test 5, destructive 4 (the brief's `control` is `session`+`settings` in the file); `test` routes (simulator knobs) are served in production | `crates/server/data/api-routes.json` |
| Confirmation | `confirm: true` is required for Go to, solve-and-go, home/flip family, file delete | `api.rs:376, 1020, 1217, 1258` |
| Held motion | pad press = `{speed != 0}` → the mount moves until `{speed: 0}`; `manual_slew_until = now + 3600 s` is a marker for other logic, **not a stop**; the page sends stop on release, `blur` and `visibilitychange` | `engine.rs:3281-3304`, `web/src/components/SlewPad.tsx:24-42` |
| MCP server | password from file or env; refuses tags beyond read/debug to a non-local Pi without a password | `scripts/rustflare-mcp.py:26-29, 234-237` |
| PWA | `manifest.webmanifest` only; **no service worker** | `web/public/manifest.webmanifest` |
| Box clock | `status.clock.ntp_synchronized`; no server time or time zone in the status | measured status |
| Heartbeat | the capture-state file is rewritten every 10 s (`engine.rs:1047`); the #427/ADR 0052 engine heartbeat is **not on main** (not verified) | |

## 3. Part 1: gaps to close in the current app, ranked

Value: what it buys for a remote and disconnect-tolerant future. Cost: person-days with agents. Risk: of the change itself. All are testable on the simulators unless marked.

| # | Gap | Value | Cost | Risk | Sim-testable |
|---|---|---|---|---|---|
| 1 | Dead-man lease for held motions (pad slew, focuser jog, rotator jog) | critical | 2-3 d | low | yes |
| 2 | Request ids, idempotency and client time-outs | high | 3-4 d | low | yes |
| 3 | Lighter status: no push for `perf`-only changes, a delta stream, a rate class | high | 4-6 d | medium (every client reads status) | yes |
| 4 | Liveness: WebSocket ping/pong, a stale-status watchdog in the page, an honest "connection lost" chip | high | 2 d | low | yes (proxy that stalls) |
| 5 | A written safe-on-disconnect policy (what continues, what stops) | high | 1 d ADR + 2 d code | low | yes |
| 6 | Box time and time zone in the status; times shown in the box's zone when they differ | medium | 1-2 d | low | yes |
| 7 | Live view for slow links: `w=`, `q=`, still-polling mode, per-client defaults | medium | 2-3 d | low | yes |
| 8 | Remote-safe downloads: resumable folder download, ETag | medium | 2-3 d | low | yes |
| 9 | Controller/observer arbitration (who holds the controls) | medium (high once remote) | 4-5 d | medium (UI) | yes |
| 10 | Audit log of commands | medium | 2-3 d | low | yes |
| 11 | Health beyond the engine: systemd watchdog on the engine heartbeat, a tiny status sidecar | medium | 3-4 d | medium (restart during a recording) | partly |
| 12 | Service worker shell (needs HTTPS) | medium | 3 d | medium (stale-cache bugs) | yes on localhost |
| 13 | Rate limiting and body limits | low-medium | 1 d | low | yes |
| 14 | Updates from the UI with rollback | medium | 5 d | high | no (needs a package) |
| 15 | Remote power and recovery (hardware watchdog, smart plug) | for an observatory | docs + 2 d | low | no |

### 3.1 Dead-man lease for held motions (rank 1)

A pad press is a "start moving" request. Over a tunnel, three things lose the stop: the network drops between press and release, the phone sleeps (the browser may freeze timers before `visibilitychange` sends anything), or the stop times out and is not retried. The mount then runs until a hard limit, or until the AM3's own 19-minute meridian rule, or into the pier.

Design:

- `POST /api/mount/slew {axis, speed, lease_ms}`. A held motion expires after `lease_ms` (default 1500 for a request that does not say, 3000 at most) unless it is renewed by the same request every 500 ms (`POST /api/mount/slew/renew {axis}`) or by a WebSocket message `{type: "renew", axis}`. On expiry the engine sends the stop through the existing path, including the HAE69C stop confirmation (ADR 0030), and logs `lease_expired` with the client id.
- Old pages send no `lease_ms`. Give them the default, and have the page renew while the button is held. The renewal costs about two small requests a second while pressed.
- The same rule applies to focuser and rotator jogs. Go to, home, flip and search-home are bounded by the mount itself, so they need no lease. They do need the stop to be reachable (rank 4).
- Test: a Playwright test presses the pad, cuts the connection (`page.route` abort, or close the context) and expects `mount.slewing == false` within 2 s. A Rust unit test does the same against the simulator mount.
- ADR: "held motions are leases".

### 3.2 Request ids, idempotency and time-outs (rank 2)

`api()` has no time-out. A request lost in a tunnel leaves a spinner on screen for ever, and a person who presses again sends the command twice: two Go tos, two recordings started, a calibration restarted.

- The page sends `X-Request-Id: <uuid>` on every request, and the same id on a retry.
- For non-GET requests the server keeps `(client, request id) → response` for 10 minutes in a small LRU (about 1,000 entries). A repeat gets the stored answer with `Idempotent-Replay: true`, and the command is not sent again. The id is the journal's `request_id` (section 1).
- Client time-outs: 8 s for commands and 20 s for plans, then "no answer from the box: it may or may not have happened". The page then reads the status or the journal by `request_id` to find out. It does not retry `moves` or `destructive` requests by itself.
- The id appears in `docs/reference/api.md` and in the MCP server, which also retries.

### 3.3 Status bandwidth (rank 3): measured

Method: `node` with its built-in WebSocket, against the release server on the simulators. The script is `.local/remote-measure/ws-measure.mjs`. Deflate figures are `zlib` raw deflate per message (without context) and an approximation with context (the previous message primes the window). Merge patch means RFC 7396-style changed leaves only.

| Situation | msgs/s | avg msg | raw | deflate, no context | deflate with context (approx.) | merge patch | merge patch + deflate |
|---|---|---|---|---|---|---|---|
| No devices (30 s) | 0.05 | 4.5 KB | 0.2 KB/s | 0.1 KB/s | | | |
| Simulated camera + mount, idle | 5.97 | 9.7 KB | **57.8 KB/s** | 19.8 KB/s | 3.5 KB/s | 10.5 KB/s | 3.8 KB/s |
| Same, recording bursts | 5.83 | 9.7 KB | **56.5 KB/s** | 19.2 KB/s | 2.8 KB/s | 9.0 KB/s | 3.2 KB/s |

Findings:

- **`perf`, `camera`, `mount` and `seq` change in every message** (174 of 174 while recording). `perf` (timing of the engine loop) alone keeps the push at the 7/s ceiling. `camera` is the largest key (4.5 KB, its control list) and changes each time because of live values.
- 57.8 KB/s is about 0.46 Mbit/s and **about 208 MB an hour per client**. On a phone on mobile data that is the whole problem. Two clients double it.
- **permessage-deflate:** axum 0.7.9 uses tungstenite 0.24, and I found no permessage-deflate support in that version (not verified in its source; newer tungstenite versions may add it). Do not plan on it. Do application-level deltas instead. Deflate over a delta stream would be a later upgrade.

Recommendation, in this order:

1. Publish only when something other than `perf` and pure counters changed, or at 1/s at most. Move `perf` to `GET /api/debug/perf`, or push it at 1/s.
2. A `status_delta` message on the protocol-2 WebSocket (after the hello of section 1): a full `status` on connect, then merge patches carrying `status_seq`. On a gap in `status_seq` the client asks for a full status. This takes 58 down to about 9-10 KB/s with no compression.
3. A rate class in the hello: `{"rate": "live" | "remote" | "glance"}`. `remote` is at most 2/s, `glance` (a fleet dashboard) at most 0.2/s and only a summary (rank 9 and section 4.7).
4. Split the camera's static control descriptions (`min`, `max`, names) from live values: the descriptions only change when a camera opens.

Old pages keep getting full snapshots, so nothing breaks.

### 3.4 Liveness (rank 4)

- Server: a WebSocket ping every 15 s. Cloudflare's proxy read timeout is 100 to 125 s by its own pages ([524](https://developers.cloudflare.com/support/troubleshooting/http-status-codes/cloudflare-5xx-errors/error-524), [limits](https://developers.cloudflare.com/fundamentals/reference/connection-limits/)), and with no camera open the status today is quiet for whole minutes (measured: 1 message in 20 s). An application message `{type: "tick", server_time_unix_ms}` every 10 s doubles as the clock (rank 6).
- Page: a socket that says "open" but sent nothing for 3x the expected interval counts as dead. The page then closes it, reconnects with backoff (1, 2, 4 s, up to 15 s, with jitter) and resumes the journal by `since`.
- "Connection lost" is a chip (ADR 0022). Controls that act are greyed with the reason; the last picture stays with its age shown. See the wireframe in 5.6.

### 3.5 Safe-on-disconnect policy (rank 5)

Write it as an ADR: "**The box never depends on a client being connected**". Today that is already true for recordings, tracking and guiding, and that is right for a remote observatory. The rule becomes:

| State when the last controller disappears | What the box does |
|---|---|
| Held motion (pad, jog) | stops at lease expiry (3.1) |
| Go to, home, flip in progress | completes (bounded by the mount); journal records it |
| Tracking, guiding, recording, sequence | continues; nothing is undone |
| A flip due, an auto-flip off | as today (the AM3 stops tracking about 19 min past the meridian) |
| Optional, off by default: "park when no controller for N min and nothing is recording" | for unattended setups; needs a park position per mount (deep-sky) |

Also state what a reconnecting client sees: the journal since its last `seq`, and the request ids it sent with their outcomes.

### 3.6 Clock and time zones (rank 6)

A remote observatory is often in another time zone than its owner. File and folder names use the box's local time (ADR 0031), so the UI must say which zone.

- Add to the status: `clock.server_time_unix_ms`, `clock.tz` (IANA name, from `/etc/localtime`) and `clock.utc_offset_min`.
- The page computes `skew = server_time - (now + rtt/2)`. When the client's zone differs, the page shows box times with the box's zone, for example "21:03 (box, UTC-6)". Countdowns are computed from `server_time`, never from the client's clock.
- Skew over 2 s gets a notice, because the Sun's position and the mount's clock depend on the box's time.

### 3.7 Live view on slow links (rank 7)

Measured over 10 s: about 11 fps at about 15 KB a frame, about 165 KB/s, or 29 KB/s with `?fps=2`.

- Add `w=` (maximum width, 320 to 1280) and `q=` (JPEG quality, 30 to 90) to `/stream.mjpg` and `/snapshot.jpg`. Each distinct `(w, q)` costs one more encode, so cache by key. The encoder thread already skips encoding when nobody watches.
- A "still" mode in the page: poll `/snapshot.jpg?w=640&q=60` every N seconds. Over Cloudflare this is the default (section 4.3). It also works through proxies that buffer multipart responses.
- The page chooses a default from the connection type (`remote` from the hello) and shows the byte rate in a chip, for example "Live view 30 KB/s".
- An `<img>` element cannot send an `Authorization` header. That is why section 4.2 uses a cookie, or `?ticket=` for another origin.
- Later: WebCodecs/H.264 is not worth it on a Pi (the Pi 5 has no hardware H.264 encoder; not verified for the CM5).

### 3.8 Downloads over a tunnel (rank 8)

- Single files already resume (206 verified). Add an `ETag`, so a resumed download can check it is the same file (`If-Range`).
- A folder is a tar streamed in one go, with no resume. Over a tunnel that drops, 72 files of 2 GB restart from zero. Two options: offer "download files one by one" (the browser resumes each; Chrome may ask to allow multiple downloads), or have the box write the tar to the drive first and serve it with Range. Prefer the first; the second doubles disk writes.
- The token-based two-step plan is good over Cloudflare: the `POST` returns at once. Keep long work out of a single request (the 100 s limit).

### 3.9 Several clients: controller and observer (rank 9)

- Every client sends `client_id` and a label in the hello. The status gets `clients: {count, controller}`.
- At most one client holds **control** at a time. It takes control explicitly ("Take control"), or implicitly with its first `moves` command if nobody holds it. Another client sees "Diego's laptop is in control · Take over". Taking over is allowed for a controller-role token, is logged, and the previous holder sees a chip.
- This is a soft lock. The API refuses a `moves` command from a non-holder with 409 and `{"error": "...", "holder": ...}`, and accepts it with `take_control: true`. It never blocks the local physical user: a session from the LAN can always take over. `read` is never locked.
- The control lapses when its holder's WebSocket has been gone for 60 s.
- Observers (role, section 4.2) never get control.

### 3.10 to 3.15 in brief

- **Audit (10):** see section 1. Log every command tagged `moves`, `destructive`, `settings` or security with its actor, request id and result.
- **Health (11):** the engine heartbeat (#427) is the input. A systemd `WatchdogSec=60` with `sd_notify` from the HTTP side, sent only while the heartbeat is fresh, restarts a hung engine. This is risky during a recording: the stop path flushes the RAM buffer (`TimeoutStopSec=180`), so restart only when the engine heartbeat is older than 60 s **and** the capture-state file says idle, or older than 300 s in any state. A sidecar (`rustflare-health`, a 100-line static page on port 8082 served by a separate tiny binary or a socket-activated unit) answers "the app is down, here are the last 50 lines of its log and a Restart button". It is optional; the `rustflare-diag` path already covers much of it.
- **Service worker (12):** requires a secure context ([MDN](https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts/features_restricted_to_secure_contexts)), so it only works over the tunnels' HTTPS, the private CA, or localhost. It caches the app shell and keeps the last status in IndexedDB. It shows "box unreachable since 21:03" with the last state instead of Safari's error page. Version the cache by `status.version` and never serve a cached shell against a newer server without reloading.
- **Rate limiting (13):** login limits as in 4.2; a 1 MB body limit on JSON routes; `test` routes (served in production today) only with `--test-mode`.
- **Updates (14):** a root helper `rustflare-update` (polkit-allowed like `rustflare-diag`). It refuses while recording (as `pi-deploy.sh` does), keeps the previous `.deb` in `/var/lib/rustflare/rollback/`, installs the new one, waits for `/api/status` to answer within 60 s, and otherwise reinstalls the previous one. The UI shows the outcome from the journal. Not testable on the simulators; test on a VM.
- **Power and recovery (15):** document the Pi's hardware watchdog (`RuntimeWatchdogSec`) and a smart plug driven from outside the box. Startup already reconnects devices and resumes tracking and guiding within 15 minutes (`docs/guide/updating.md:18`), which is what a remote observatory wants.

## 4. Part 2: discovery, security and remote setup

### 4.1 Discovery

**What to advertise** (DNS-SD, RFC 6763):

| Service | Why | Port |
|---|---|---|
| `_rustflare._tcp` | our own clients (the fleet dashboard, a native app, `rustflare-diag`) find boxes without guessing | the HTTP port in use |
| `_http._tcp` | macOS Safari's Bonjour list, Windows' "Network" in Explorer (unverified), generic browsers of services | same |
| `_https._tcp` | only when HTTPS is on | the HTTPS port in use |

Instance name: `RustFlare astropi` (renamable in Security; the default is the host name). TXT keys for `_rustflare._tcp` (each short; `txtvers` first):

| Key | Example | Notes |
|---|---|---|
| `txtvers` | `1` | |
| `id` | `b7k2x9` | box id: random at first start, saved in the settings file; **not** a serial or MAC address |
| `ver` | `0.25.0` | app version |
| `api` | `2` | major API/WebSocket protocol (section 1) |
| `mode` | `solar` / `deepsky` / `unset` | owner's "one box, one mode" |
| `setup` | `new` / `ready` | `new` = first-run not done |
| `auth` | `open` / `password` | the client knows whether to show a login; anyone on the LAN can find this out by trying anyway |
| `tls` | `0` / `1` | plus the `_https._tcp` port |
| `path` | `/` | conventional for `_http._tcp` |

Never in TXT: site coordinates, camera serials, the tunnel URL, user names.

**Who publishes:**

- **Recommended: avahi-daemon through its D-Bus API** (`org.freedesktop.Avahi.EntryGroup`). Raspberry Pi OS ships and starts avahi; the docs already require it (`pi-setup.md:63`, `install.md:60`). Over D-Bus an unprivileged service user can add and update entries, with no root and no file in `/etc/avahi/services/` (the default avahi D-Bus policy allows this; verify on Debian 12 and Ubuntu 24.04). The server already depends on `zbus` (it filters its logs, `main.rs:83`), so this costs no new native dependency. TXT and port can change at run time (setup state, port fallback).
- **Fallback: in-process `mdns-sd`** (0.23.0 of 2026-12-14, MIT OR Apache-2.0, about 9.7 M downloads, no async runtime, pure Rust, so arm64 is fine). Use it only when avahi's D-Bus name is absent. Two responders on one host fight over port 5353 and over who answers the host name, so never run both.
- Not a static `/etc/avahi/services/rustflare.service` from the postinst: it cannot follow the port fallback or the setup state.

**What the clients do with `.local`:**

| Client | `.local` names | DNS-SD browsing | Source |
|---|---|---|---|
| macOS, iOS, iPadOS | yes, natively | yes (Safari's Bonjour menu was removed years ago; native apps browse) | system |
| Windows 10/11 | native mDNS since 1703; host-name resolution reported from about 1903 (sources disagree) | not exposed to browsers | [Microsoft networking blog](https://techcommunity.microsoft.com/blog/networkingblog/mdns-in-the-enterprise/3275777), [Wikipedia](https://en.wikipedia.org/wiki/Multicast_DNS) |
| Android 12 and later | the system resolver resolves `.local` since a Mainline update of November 2021 (not over VPN or mobile data); reports from users vary | apps through NSD; browsers do not browse | [Android DNS resolver](https://source.android.com/docs/core/architecture/modular-system/dns-resolver), [Esper](https://www.esper.io/blog/android-dessert-bites-26-mdns-local-47912385) |
| Android 11 and older | no | | same |
| Linux desktops | yes with `nss-mdns` (most desktops) | yes | |

So `.local` is good enough for most people, and the docs' "use the IP on Android" stays as a fallback for older phones. Note that **a phone on a VPN (Tailscale on) does not resolve `.local` on Android**. Remote users use the tailnet name instead.

**Host name policy:**

- Do not rename the OS host name silently. The person chose `astropi` in Raspberry Pi Imager ([Imager docs](https://www.raspberrypi.com/documentation/computers/imager.html)).
- If the host name is the default `raspberrypi`, or another box with the same name answers on the network, the first-run page offers to rename it to `rustflare-<4 chars of box id>`, through `hostnamectl` over D-Bus (`org.freedesktop.hostname1`) with a polkit rule the postinst adds. avahi handles a name conflict by itself (`astropi-2.local`), which surprises people, so the page shows the name actually in use (`status.box.mdns_name`).

**When there is no mDNS** (an Android 11 phone, a guest network that isolates clients, a corporate network):

1. The first-run page, and a printable sticker, show a **QR code** with `http://<ip>:<port>/` and the box id (rendered by the page; a box with an HDMI screen could also show it).
2. The router's device list, or `rustflare-diag` on the box, which prints the addresses.
3. The existing hotspot (`rustflare-hotspot`, `http://10.42.0.1`).
4. Raspberry Pi Imager already sets the host name, Wi-Fi, user and SSH before first boot. Trixie-based images use cloud-init files on the boot partition ([Raspberry Pi news](https://raspberrypi.com/news/cloud-init-on-raspberry-pi-os)). A `rustflare.txt` on the boot partition (a box name and an initial password hash) fits the same pattern. It is optional and later.
5. USB gadget mode (the Pi as a USB-Ethernet device for a laptop) and Bluetooth LE provisioning (Improv-style): only on demand. Both are real work for a small gain, given the hotspot.

**Ports:**

- Default to **80** by adding `AmbientCapabilities=CAP_NET_BIND_SERVICE` and `CapabilityBoundingSet=CAP_NET_BIND_SERVICE` to `rustflare.service` (the service runs as `rustflare`, `rustflare.service:15`). Not `net.ipv4.ip_unprivileged_port_start`, which is system-wide.
- At start: try 80. On `EADDRINUSE` (another web server, a Pi-hole) log `port_fallback` and use 8080. **Always also listen on 8080**, serving the same app (not a redirect): Home Screen apps and the docs use `:8080`, and a redirect would change the origin and lose the page's saved state.
- HTTPS: 443 if the private CA is set up, otherwise 8443. Advertise the ports actually bound in DNS-SD and `status.box.ports`.
- `RUSTFLARE_BIND` keeps working and wins over the defaults.
- HTTP to HTTPS redirect: keep today's behaviour (a landing page, not a blind redirect, `security.rs:76-86`), but only when the person has turned HTTPS on. On by default it would just show certificate errors.

**TLS: the options and what they cost the user:**

| Option | Clicks for the user | Phone warnings | Secure-context features (service worker, location, wake lock, clipboard, notifications) | Verdict |
|---|---|---|---|---|
| Plain HTTP on the LAN | 0 | none | **no** (`.local` over HTTP is not a secure context; only `localhost` is) | default for the LAN |
| Bare self-signed certificate | 0 | every visit, every device | yes after clicking through (and iOS Home Screen apps fail) | never |
| Private CA (`rustflare-tls`, exists) | about 8 taps on iOS, more on Android (needs a screen lock) | none once installed | yes | keep as the "advanced LAN" option; add a button in Security instead of `sudo` |
| Let's Encrypt DNS-01 for a name the owner controls (`scope.example.com` resolving to the LAN IP) | a domain, an API token for its DNS | none | yes | an advanced option later; certificate transparency makes the name public |
| A project-run domain with per-box certificates (`*.b7k2x9.rustflare.example` resolving to private IPs, like plex.direct) | 0 | none | yes | needs running a DNS service and issuing certificates for everyone: **no** (a service to run for ever, and some routers block DNS answers with private IPs) |
| Tailscale `tailscale serve` (Let's Encrypt for `box.tailnet.ts.net`) | in the Tailscale wizard | none | yes | **the recommended remote path**; the machine name is published in CT logs ([Tailscale](https://tailscale.com/kb/1153/enabling-https)) |
| Cloudflare edge | in the Cloudflare wizard | none | yes | the second remote path |

**Recommendation:** plain HTTP on the LAN, with the page saying so in Security ("Not encrypted on this network"). HTTPS for remote comes from the tunnel. The private CA stays as an option, moved from the command line into a Security button. Chrome's **Local Network Access** prompt (Chrome 141/142, [Chrome blog](https://developer.chrome.com/blog/local-network-access)) means a UI served from a public origin, for example a hosted dashboard, can only reach a box's private address after a permission prompt. The fleet dashboard should therefore be served **by a box** or shipped as an app, not hosted on the web.

### 4.2 Security model

**Threats:**

| Who | Can | What stops it |
|---|---|---|
| A guest on the home or club Wi-Fi | today: move the mount, delete files, power off | a password (or observer-only open access) |
| The internet | nothing today (nothing is exposed); with a tunnel: everything | mandatory auth on the tunnel listener, plus the tunnel's own access control |
| A lost or compromised phone | holds a session or token | per-device sessions listed with revoke; tokens with scopes; password change revokes all |
| A shared observatory network (several owners' boxes) | as a guest, plus ARP spoofing reads plain-HTTP passwords | HTTPS (CA or tunnel), cookies flagged `Secure` when on HTTPS, an observer default |
| A malicious web page in the same browser (CSRF, DNS rebinding) | POSTs to `http://astropi.local/api/...` from another site | Origin and Host checks (below), `SameSite` cookies, JSON-only bodies |

**What must be authenticated** once a password exists: everything except `/`, static assets, `/api/auth/*` login routes, `/rustflare-ca.crt` and a minimal `/api/hello` (box id, name, version, `auth` mode: what DNS-SD already says). Reads are included: the status carries the site's coordinates.

**Roles, mapped onto the existing tags:**

| Role | Tags allowed | Typical holder |
|---|---|---|
| observer | `read` (with a redacted status: no site, no serials) | a friend, a club screen, a fleet dashboard's glance |
| controller | `read`, `session`, `settings`, `moves`, `debug` (except `/api/debug/internal/*`) | the owner's phone and laptop, the MCP server for an agent at the scope |
| admin | everything, plus security, remote access, tokens, `destructive`, updates, power | the owner |
| (`test` tag) | only with `--test-mode` | Playwright |

The safety tag already in `api-routes.json` becomes the authorisation table. A new route cannot be added without one, so it cannot be added without a role either. Add a `security` tag for the new routes.

**Credentials:**

- **Browser sessions:** `POST /api/auth/login {password}` sets a cookie `rf_session` (random 256-bit; stored server-side as a SHA-256 hash): `HttpOnly`, `SameSite=Lax`, `Path=/`, `Secure` when the request came over HTTPS (directly or with the tunnel's forwarded scheme). It lasts 30 days, sliding. The session table holds role, label ("iPhone Safari", editable), created, last seen and last address. Leaving HTTP Basic: keep accepting `RUSTFLARE_PASSWORD` and Basic for one release (scripts, the MCP server) and mark it deprecated.
- **API tokens** for scripts, the MCP server, other UIs and the fleet dashboard: `Authorization: Bearer rf_<role-letter>_<random>`, shown once and stored hashed. Each has a role, a label, an optional expiry and an optional origin allowlist. Revocable.
- **Pairing** instead of typing a token. On the box, an admin presses "Add a device", and the box shows a QR code and a 6-digit code valid 5 minutes with a chosen role. The other device (phone, dashboard, desktop app) posts the code to `/api/auth/pair` and gets a token. This is the "several scopes" entry path.
- **The WebSocket:** a browser cannot set headers on a WebSocket. On the same origin the cookie is sent with the upgrade. From another origin or a native app: `POST /api/auth/ws-ticket` (bearer) returns a ticket valid 30 s for one use, sent as `/api/ws?ticket=...`. Not in the subprotocol header: some proxies log it, and the ticket is single-use anyway. MJPEG `<img>` on another origin uses `?ticket=` too.
- **Passwords:** argon2id (`argon2` crate 0.6.0, MIT OR Apache-2.0) with m=19 MiB, t=2, p=1 (OWASP's minimum; about 50-100 ms on a Pi 5, not measured). Stored in `/var/lib/rustflare/auth.json` (0600), not in `rustflare.json`, which diagnostics bundles copy. At least 8 characters; no other rules.
- **Brute force:** per source address, 5 free attempts, then a doubling delay up to 60 s, and 20 failures in 10 minutes blocks that address for 10 minutes. A global limit of 100 failures an hour sets an "under attack" notice. Over a tunnel the "address" is the forwarded one (`Cf-Connecting-IP`, or the tailnet peer's address), trusted only on the tunnel listener.
- **CSRF and origins:** state-changing requests must be JSON (a cross-site form cannot send `application/json` without a CORS preflight) and must carry an `Origin` that is the box itself (any of its host names, addresses and tunnel names) or an origin in the allowlist. DNS rebinding: reject requests whose `Host` is not one of the box's names or addresses (a check of about 10 lines). CORS: no `Access-Control-Allow-Origin` unless the Security page lists the origin (a UI shipped alone, a dashboard on another box). Credentials (cookies) never go cross-origin; bearer tokens do.
- **Auth over plain HTTP on the LAN:** allowed, with "Not encrypted on this network: anyone on it can read the password" under the field. The cookie is then not `Secure`. Offer HTTPS through the CA as the fix. Refusing would break "easy".
- **Defaults (the owner's proposal, endorsed):**
  - At first start the box is **open on the LAN**, and the first-run asks for a password, with "Skip for now" available.
  - While open, a chip that cannot be dismissed says "No password: anyone on this network can control the telescope · Set one" (ADR 0022: a chip, not a line that moves the controls).
  - **Any remote exposure requires a password first.** The wizards refuse to start without one, and the tunnel listener refuses all requests while no password exists.
  - A variant to consider: an "observers may watch without a password" switch, for clubs.
- **Lost password:** physical or SSH access only, with no email:
  - `sudo rustflare-server --reset-password` (or `rustflare-admin reset-password`) prints a one-time code valid 15 minutes, and the login page accepts it to set a new password.
  - Or create an empty `rustflare-reset` file on the boot partition (`/boot/firmware/`) and reboot. At start the server reads it, deletes it, logs `security.reset_by_file` to the audit log, revokes all sessions and tokens, turns any remote exposure off, and the box is back to "open on the LAN" with the chip showing.
  - The boot-partition path is readable from any computer that takes out the SD card, and that is the point.
- **Audit:** section 1. Logins (ok and failed, aggregated), password set or changed, sessions and tokens created or revoked, remote on or off, role and control changes, and every `moves`/`destructive`/`settings` command from a remote actor.

**The tunnel listener (key decision).** `cloudflared` and `tailscale serve` both forward to a local port, so every remote request reaches the app from `127.0.0.1`. If "local" meant trusted, the internet would be trusted. So:

- The app listens on a **second, loopback-only port** (`127.0.0.1:8081`, `RUSTFLARE_REMOTE_BIND`) that **always** requires a session or token and is always treated as remote. It applies the stricter defaults: observer views get still mode for the live view, and `moves` require a controller holding control.
- The wizards point the tunnels there, never at 80 or 8080.
- Optionally, for Tailscale: trust `Tailscale-User-Login` (added by `serve`, stripped from client input by Tailscale, [serve docs](https://tailscale.com/kb/1312/serve)) only on that listener, and only when the Security page maps a tailnet login to a role. That gives single sign-on with no password typing.

### 4.3 Remote setup

**Tailscale (recommended first):**

- **Licence and packaging:** the client (`tailscaled`, `tailscale` CLI) is BSD-3-Clause ([Tailscale open source](https://tailscale.com/opensource)) with packages for Debian, Ubuntu and Raspberry Pi OS at `pkgs.tailscale.com`. **Do not bundle it.** Install from their repository through a root helper, `rustflare-remote tailscale install`, that adds their signed apt source (like their install script) after showing what it will do. A box without internet, or where the person refuses, gets the command to copy.
- **Control:** the helper runs once `tailscale set --operator=rustflare` ([tailscale up docs](https://tailscale.com/kb/1241/tailscale-up)). After that the app talks to `tailscaled` without root: its CLI with `--json`, or its local API socket. Login: `tailscale up` (as operator) returns an auth URL, which the page shows as a link and a QR code for the phone. Alternatively the person pastes an **auth key** (tagged and reusable, which also disables key expiry, [key expiry](https://tailscale.com/docs/features/access-control/key-expiry)). For an untagged device, the page explains "Disable key expiry" in the admin console, or the box goes offline after 180 days (Tailscale's default; not re-verified).
- **Serving:** `tailscale serve --bg https:443 http://127.0.0.1:8081`. Persistence of `--bg` across reboots is reported by third parties, not documented in what I read, so the app re-applies it at start if it is missing. HTTPS certificates must be enabled in the tailnet's DNS page (MagicDNS + HTTPS), which publishes the machine name in CT logs. The wizard says so, and suggests a neutral machine name.
- **Funnel** (public internet through Tailscale) is **not offered**, or only behind an "I understand" step with mandatory auth. It also drops the identity headers.
- WebSocket and MJPEG through `serve`: expected to work (it is an HTTP reverse proxy); verify. No bandwidth terms like Cloudflare's for personal use.

**Cloudflare Tunnel:**

- **Requirements:** a Cloudflare account and **a domain on Cloudflare** (the free plan is fine). The person creates the tunnel and a public hostname in the Zero Trust dashboard, which gives a token. The page explains that this happens in the dashboard.
- **On the box:** `rustflare-remote cloudflare install` adds Cloudflare's apt repository (arm64 and amd64 `.deb` exist, [downloads](https://developers.cloudflare.com/tunnel/downloads/)) and runs `cloudflared service install <token>` (root; it stores the token in a file and runs `tunnel run --token-file`, [tunnel tokens](https://developers.cloudflare.com/tunnel/advanced/tunnel-tokens)). The service target configured in the dashboard must be `http://localhost:8081`. The page states this, and checks it by making a request to its own public hostname and seeing it arrive on 8081.
- **Authentication in front:** strongly recommend **Cloudflare Access** (Zero Trust free for up to 50 users, [Cloudflare blog](https://blog.cloudflare.com/teams-plans)) with an email one-time PIN policy. Our own login sits behind it as well. Scripts and the fleet dashboard use Access **service tokens** (`CF-Access-Client-Id`/`-Secret` headers); whether those headers pass on a WebSocket upgrade is not verified, so test it. A browser carries the `CF_Authorization` cookie on the upgrade.
- **Time-outs:** 100-125 s proxy read timeout ([limits](https://developers.cloudflare.com/fundamentals/reference/connection-limits/)), hence the ticks of 3.4. Long tar downloads are fine while bytes flow.
- **The video terms (checked 2026-12-14).** Cloudflare's [video delivery page](https://developers.cloudflare.com/fundamentals/reference/policies-compliances/delivering-videos-with-cloudflare/) says Tunnel public hostname traffic on Free, Pro and Business plans "is subject to the terms described on this page". An application that "appears to be serving videos or a disproportionate amount of large files" without Stream or another paid service may be redirected or restricted ([service-specific terms](https://www.cloudflare.com/service-specific-terms-application-services/)). An MJPEG live view at 165 KB/s for hours, plus multi-GB SER downloads, is exactly what that text describes. Enforcement is discretionary and community reports vary.
- **So over Cloudflare:** the live view defaults to stills (`/snapshot.jpg?w=640&q=60` every 5 s, about 6 KB/s), "Live" is a deliberate switch with the risk written under it, and large downloads show a note recommending Tailscale. **Tailscale is the recommended remote path for image data.**

**Alternatives:** WireGuard directly or reverse SSH (document for experts only), ZeroTier (not offered), a relay of our own (**no**: a service to run and pay for, for ever).

**What the app must never do:** open a router port (UPnP/NAT-PMP); expose anything to the internet without auth; enable Tailscale Funnel or a Cloudflare public hostname without Access by default; serve `test` routes remotely; store a tunnel token or password in `rustflare.json` (diagnostics bundles copy it); log tokens, cookies or tunnel tokens; treat loopback as trusted.

### 4.4 to 4.9 Screens (low-fidelity)

Phone at 390 px (about 44 characters), desktop at about 90. They follow ADR 0022 (fixed screen, chips) and ADR 0046 (cards).

#### 4.4 First run

```
 390 px                                      
┌──────────────────────────────────────────┐
│ RustFlare                     step 1 of 3│
│                                          │
│ Name this box                            │
│ ┌──────────────────────────────────────┐ │
│ │ astropi                              │ │
│ └──────────────────────────────────────┘ │
│ Address on this network:                 │
│   http://astropi.local                   │
│   http://192.168.1.50   [QR]             │
│ (the QR opens this page on a phone)      │
│                                          │
│                              [ Next ]    │
└──────────────────────────────────────────┘
┌──────────────────────────────────────────┐
│ Set a password                step 2 of 3│
│ ┌──────────────────────────────────────┐ │
│ │ ••••••••••                       👁  │ │
│ └──────────────────────────────────────┘ │
│ Needed for remote access. On this        │
│ network it is not encrypted (HTTP).      │
│                                          │
│ [ Skip for now ]          [ Set ]        │
│ Without one, anyone on this Wi-Fi can    │
│ move the telescope.                      │
└──────────────────────────────────────────┘
┌──────────────────────────────────────────┐
│ What do you image?            step 3 of 3│
│  ( ) The Sun, the Moon and planets       │
│  ( ) Deep sky                            │
│ You can change this in More > Settings.  │
│                           [ Start ]      │
└──────────────────────────────────────────┘
```

(The eye in the password field stands for a "show" toggle.) Desktop shows the same three steps side by side in one card, with the QR code larger.

#### 4.5 More > Security

```
 390 px                                      
┌──────────────────────────────────────────┐
│ ‹ More          Security                 │
│ Password      ● set · changed 12 Dec     │
│               [ Change ]                 │
│ This network  Not encrypted (HTTP)       │
│               [ Turn on HTTPS… ]         │
│ Devices with access                      │
│  iPhone Safari   admin   now      [✕]    │
│  MacBook         admin   2 h      [✕]    │
│  MCP agent       ctrl    token    [✕]    │
│  Club screen     observer token   [✕]    │
│               [ Add a device (QR) ]      │
│ Observers without password   [ off ]     │
│ Allowed other origins  none  [ Edit ]    │
│ Recent security events     [ Open log ]  │
└──────────────────────────────────────────┘
```

```
 desktop
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ Security                                                                                │
│ ┌ Password ─────────────────┐ ┌ Devices with access ─────────────────────────────────┐ │
│ │ set · changed 12 Dec      │ │ name          role      last seen   from       ✕     │ │
│ │ [Change] [Sign out all]   │ │ iPhone Safari admin     now         LAN              │ │
│ └───────────────────────────┘ │ MacBook       admin     2 h         tailnet          │ │
│ ┌ This network ─────────────┐ │ MCP agent     controller token       LAN             │ │
│ │ HTTP, not encrypted       │ │ [Add a device: QR + code]  [New API token…]          │ │
│ │ [Turn on HTTPS (local CA)]│ └──────────────────────────────────────────────────────┘ │
│ └───────────────────────────┘ ┌ Security log (admin) ────────────────────────────────┐ │
│                               │ 21:03 login failed ×4 from 100.101.2.3 (tailnet)     │ │
│                               │ 20:10 token "Club screen" created (observer)         │ │
│                               └──────────────────────────────────────────────────────┘ │
└───────────────────────────────────────────────────────────────────────────────────────┘
```

#### 4.6 More > Remote access (Tailscale; Cloudflare has the same shape)

```
 390 px: the states, top to bottom as they happen
┌──────────────────────────────────────────┐
│ ‹ More        Remote access              │
│ Off. Nothing on this box is reachable    │
│ from outside your network.               │
│                                          │
│ Tailscale  (recommended: private, fast,  │
│            live view allowed)            │
│   Not installed      [ Install… ]        │
│ Cloudflare (a web address, needs a       │
│            domain; stills by default)    │
│   Not installed      [ Install… ]        │
└──────────────────────────────────────────┘
 Password missing:
│ ⚠ Set a password first. Remote access    │
│   needs one.            [ Set password ] │
 Installed, logged out:
│ Tailscale  installed · not logged in     │
│   [ Log in ]  or  [ Paste an auth key ]  │
 Logging in:
│ Open this link on any device signed in   │
│ to Tailscale:  login.tailscale.com/a/…   │
│ [QR]                waiting…  [Cancel]   │
 Serving:
│ ● Reachable on your tailnet              │
│ https://astropi.tail1234.ts.net  [QR]    │
│ Key expires 12 Jun 2027 ⚠ [How to stop]  │
│ [ Stop serving ]  [ Log out ]            │
 Error:
│ ✕ Tailscale is not running on this box   │
│   (tailscaled stopped). [ Try again ]    │
│   Last message: "NeedsLogin"             │
```

Cloudflare-specific lines: "Paste the tunnel token from the Cloudflare dashboard (Zero Trust › Networks › Tunnels)". "Set the service to http://localhost:8081". A check: "✓ https://scope.example.com reaches this box". A warning: "⚠ No Cloudflare Access policy found in front: anyone who finds the address reaches the login page". The live view note: "Live view over Cloudflare: stills every 5 s · [Live (uses more data; Cloudflare's terms limit video)]".

#### 4.7 Connection lost and reconnect

```
 390 px
┌──────────────────────────────────────────┐
│ [ picture, last frame, dimmed ]          │
│ ┌──────────────────────────────────────┐ │
│ │ ● Connection lost 0:42 · retrying 4s │ │  ← chip on the picture
│ └──────────────────────────────────────┘ │
│ Last known: recording burst 12/40,       │
│ guiding 0.6″ RMS (as of 21:03 box time)  │
│ The box carries on without you.          │
│ [Move] [Track] (greyed: "no connection") │
└──────────────────────────────────────────┘
 After reconnect, one line in the status bar:
 "Back · 37 events while away · [Show]"
 (if a gap: "Back · some events were lost (box restarted 21:20)")
```

#### 4.8 A read-only observer link

```
 390 px
┌──────────────────────────────────────────┐
│ astropi · watching (read-only)           │
│ [ picture: stills every 5 s ]            │
│ Sun · tracking · recording 12/40         │
│ Guiding 0.6″ RMS · 21:03 box time        │
│ (no controls, no files, no site shown)   │
└──────────────────────────────────────────┘
```

It is created in Security, "Add a device", as an observer token. A link with a token in the fragment (`#t=...`, never sent to logs) that the page exchanges for a session.

#### 4.9 Several scopes: the dashboard entry

```
 desktop (served by any box, or a desktop app)
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ My scopes                                                     [ + Add a scope ]        │
│ ┌ astropi (solar) ─────────┐ ┌ ds-north (deep sky) ─────┐ ┌ club-c14 ────────────────┐ │
│ │ ● recording 12/40         │ │ ● guiding 0.42″          │ │ ○ unreachable 6 min      │ │
│ │ Sun tracked, 0 alerts     │ │ M31 L 34/120 · −10.0 °C  │ │ last: parked 20:55       │ │
│ │ LAN · 3 KB/s              │ │ tailnet · 1 alert ⚠       │ │ Cloudflare              │ │
│ └───────────────────────────┘ └──────────────────────────┘ └──────────────────────────┘ │
└───────────────────────────────────────────────────────────────────────────────────────┘
 Add a scope:
  Found on this network:  RustFlare astropi (b7k2x9) · RustFlare ds-north
  Or an address:  [ https://ds-north.tail1234.ts.net ]
  Then on that box: More › Security › Add a device → type the 6-digit code [ ______ ]
  (or scan its QR with this device)
```

The dashboard uses the `glance` rate class and an observer or controller token per box. Its alerts come from each box's journal (`severity >= warn`).

### 4.10 API surface

New routes. Each goes in `api-routes.json` with a tag, and the OpenAPI document is regenerated.

| Method | Path | Who | Request / response sketch | Tag |
|---|---|---|---|---|
| GET | `/api/hello` | anyone | `{box_id, name, version, api: 2, mode, setup, auth: "open"\|"password", tls, ports}` | `read` (public) |
| POST | `/api/auth/login` | anyone (rate-limited) | `{password, label?}` → sets `rf_session`; `{role, expires}` | `security` (public) |
| POST | `/api/auth/logout` | session | revokes this session | `security` |
| GET | `/api/auth/me` | any authenticated | `{role, kind, label, client_id}` | `read` |
| PUT | `/api/auth/password` | admin, or open box (first run), or reset code | `{current?, new, reset_code?}`; revokes other sessions | `security` |
| GET | `/api/auth/sessions` | admin | list (no secrets) | `security` |
| DELETE | `/api/auth/sessions/:id` | admin | revoke | `security` |
| POST | `/api/auth/tokens` | admin | `{label, role, expires_days?, origins?}` → `{id, token}` (shown once) | `security` |
| DELETE | `/api/auth/tokens/:id` | admin | revoke | `security` |
| POST | `/api/auth/pairing` | admin | `{role, label}` → `{code: "482913", qr_url, expires}` | `security` |
| POST | `/api/auth/pair` | anyone with the code (rate-limited) | `{code, label}` → `{token, role, box_id}` | `security` (public) |
| POST | `/api/auth/ws-ticket` | any authenticated | → `{ticket, expires_in: 30}` | `read` |
| GET/PUT | `/api/security` | admin | `{open_observers, allowed_origins, trust_tailscale_identity: {login: role}}` | `security` |
| GET | `/api/audit?since=` | admin | `{epoch, head, records}` | `security` |
| GET | `/api/remote` | admin | `{tailscale: {state, url?, key_expiry?, error?}, cloudflare: {state, hostname?, access?, error?}}` | `read` (admin) |
| POST | `/api/remote/tailscale/:action` | admin | `install`, `login` (→ `{auth_url}`), `authkey {key}`, `serve`, `unserve`, `logout` | `security` |
| POST | `/api/remote/cloudflare/:action` | admin | `install`, `token {token}`, `check`, `remove` | `security` |
| POST | `/api/control` | controller | `{take: true}` / `{release: true}` | `session` |
| POST | `/api/mount/slew/renew` | controller holding control | `{axis}` | `moves` |
| PUT | `/api/box` | admin | `{name, rename_host?: bool}` | `settings` |

Changed routes: every non-GET accepts `X-Request-Id`. `/api/mount/slew` (and the jogs) accept `lease_ms`. `/stream.mjpg` and `/snapshot.jpg` accept `w`, `q` and `ticket`. `/api/ws` accepts `ticket` and the protocol-2 hello (section 1) with `rate`.

**WebSocket handshake (protocol 2):** upgrade with a cookie or `?ticket=` → the client sends `hello {proto: 2, client_id, label, rate, resume}` → the server sends `welcome {box_id, epoch, head, server_time_unix_ms, role, control: {holder}}` → then `status` (full), `status_delta`, `event`, `gap`, `tick` and `control` messages; from the client, `renew {axis}` and `ping`. Auth fails at the upgrade with 401 (the browser sees a close), and the page then shows the login.

**Status fields added:**

- `box {id, name, mdns_name, ports}`
- `access {mode: "open"|"password", https, remote: {tailscale, cloudflare}, reminder}`
- `clock {server_time_unix_ms, tz, utc_offset_min, ntp_synchronized}`
- `clients {count, controller: {client_id, label} | null}`
- `lease {axis, expires_in_ms} | null`
- the observer redaction of `site` and serials

**Settings and storage:**

- `rustflare.json` gains `box.id`, `box.name`, `security.open_observers`, `security.allowed_origins`, `remote.*` choices (never secrets).
- `/var/lib/rustflare/auth.json` (0600) holds the password hash, sessions (hashed) and tokens (hashed).
- `/var/lib/rustflare/audit/` holds the audit log.
- Tunnel tokens stay where `cloudflared` and `tailscaled` keep them.

**CLI:**

- `rustflare-server --reset-password` (prints a one-time code), `--test-mode` (fixed password `test-password`, `test` routes on, refuses to bind anything but loopback).
- `rustflare-remote` (root helper, polkit-allowed only for its fixed verbs: `tailscale install|operator`, `cloudflare install|token|remove`).
- `rustflare-diag` adds "auth mode, remote state, ports bound" without secrets.

**MCP server:** takes a bearer token (`--token-file`), with the role giving the tags it may offer. An observer token offers only `read`. Keep the "password required for a non-local Pi" refusal as "token required".

**Versioning:** `api: 2` in hello and TXT.

- An old page against a new server: no hello, so bare status as today. With auth on, an old page's requests get 401 without `WWW-Authenticate: Basic` (so no browser password box), and the page reloads into the new version, which shows the login (the page already reloads on a change of `status.version`; verify that this also happens on a 401).
- A new page against an old server: no `/api/hello` (404) means a v1 server. The page then uses bare status and no login.
- `RUSTFLARE_PASSWORD` set and no `auth.json`: import it as the password (hashed) once, and log the migration.

**Test plan:**

- Unit: argon2 verify, the session store, the rate limiter, the Origin and Host checks, the role-to-tag table (a test that every route in `api-routes.json` maps to a role), ticket single use, lease expiry against the simulator mount, idempotency replay, merge-patch apply equals full status.
- Playwright: a second config project starts the server with `--test-mode` and a password. It covers first-run, login, an observer token (no controls rendered; no `site` in `/api/status`), two browser contexts (control take-over), pad press then `context.setOffline(true)` (the mount stops within 2 s), and connection-lost chip and reconnect.
- A tunnel mimic: a small Node reverse proxy in the Playwright setup that adds `Cf-Connecting-IP`, cuts any connection idle for 100 s and can stall. It checks ticks keep the WebSocket alive and that the remote listener refuses unauthenticated requests.
- mDNS: in CI, a Linux container with `avahi-daemon` and `avahi-browse -rt _rustflare._tcp` on the same network namespace. Without avahi, the `mdns-sd` fallback is browsed by `mdns-sd` itself in the test. Feasible; not tried here.
- Real devices: Tailscale and Cloudflare on the owner's Pi (manual checklist), Android 12+ `.local` on a real phone.

### 4.11 Staged plan, ADRs, effort, risks and decisions

**Stage A: solidify today's app (2.5-3.5 weeks; all on the simulators)**

1. The journal PR with the changes of section 1 (in review now).
2. The held-motion lease (3.1), with its ADR.
3. Request ids, idempotency and client time-outs (3.2).
4. A quieter status: no push for `perf`-only changes; then the protocol-2 hello, `status_delta` and rate classes (3.3).
5. Ticks, the page's liveness watchdog and the connection-lost chip (3.4); the box clock and time zone (3.6).
6. Live view `w`/`q`/still mode (3.7); ETag (3.8).
7. The safe-on-disconnect ADR (3.5).

**Stage B: identity and access on the LAN (2-2.5 weeks)**

8. Box id and name; `/api/hello`; DNS-SD through avahi D-Bus with the `mdns-sd` fallback; ports 80 and 8080.
9. Sessions, argon2id, first-run password, the reminder chip, the reset paths, `RUSTFLARE_PASSWORD` migration.
10. Roles from tags; tokens; pairing; ws-ticket; Origin and Host checks; the audit log; `--test-mode`; Playwright with a password.
11. Control holder and observers; status redaction.

**Stage C: remote (1.5-2 weeks, needs the real Pi for the last mile)**

12. The remote listener on 8081.
13. `rustflare-remote` helper; the Tailscale wizard.
14. The Cloudflare wizard with the stills default and the Access check.
15. Service worker (once HTTPS paths exist).

**Stage D: fleet (later, with the deep-sky work)**

16. The glance rate class and summary.
17. The dashboard on a box.
18. Pairing across boxes.

**ADRs that result:** (1) held motions are leases; (2) the box never depends on a client, the safe-on-disconnect table; (3) status protocol 2: hello, deltas and rate classes, the journal envelope; (4) identity: box id, DNS-SD, ports; (5) authentication and roles from the safety tags; (6) remote access only through tunnels to a remote listener that always authenticates, never UPnP; (7) the audit log separate from the journal; (8) live view over metered and tunnelled links.

**Effort:** about 7-9 person-weeks for the owner plus coding agents (A 2.5-3.5, B 2-2.5, C 1.5-2, plus about 1 week of real-device checks and docs in `docs/guide/` and `docs/reference/api.md`). The fleet dashboard is not included (2-3 more weeks).

**Risks:**

- Breaking every existing page or bookmark (mitigated by opt-in protocol 2, keeping 8080, and Basic auth for one release).
- A lockout on a remote box (mitigated by the reset file and the code; a remote box with nobody near it relies on SSH over Tailscale, so document that).
- Tunnel software changing its CLI (pin to documented commands and show raw errors).
- Cloudflare's terms (stills default, recommend Tailscale).
- The Pi's CPU for argon2 and an extra JPEG encode per `(w, q)` (measure on the Pi).
- An auth bug in a safety system (the role table test plus a review by `/security-review`).

**Decisions for the owner, with a recommendation each:**

1. **Open by default with the chip, mandatory auth for remote?** Yes, as proposed.
2. **Default port 80 plus 8080, or keep 8080 only?** 80 plus 8080.
3. **avahi D-Bus first, `mdns-sd` only as a fallback?** Yes.
4. **Plain HTTP on the LAN by default; the CA as a button; tunnels for real HTTPS?** Yes. No project-run certificate service.
5. **Install Tailscale and cloudflared from the box through a root helper, or only show commands?** The helper, with "show command" as the fallback.
6. **Tailscale identity as login (map tailnet users to roles)?** Yes, optional, Tailscale only.
7. **Over Cloudflare, stills by default?** Yes.
8. **One control holder, soft lock, and the LAN can always take over?** Yes.
9. **Two logs (journal and audit)?** Yes.
10. **A health sidecar and systemd watchdog?** The watchdog after #427 merges; the sidecar later.

## 5. What I could not verify

- The journal PR's actual code (not on disk), so section 1 answers its description.
- permessage-deflate in tungstenite 0.24, and therefore in axum 0.7.
- avahi's D-Bus policy for unprivileged publishing on Debian 12, Ubuntu 22.04/24.04 and Raspberry Pi OS Trixie.
- Whether `tailscale serve --bg` persists across reboots, and WebSocket and MJPEG through `serve` and through Cloudflare (expected to work).
- Whether Cloudflare Access service-token headers apply on a WebSocket upgrade.
- Windows' first build that resolves `.local` host names (1703 vs 1903).
- Android `.local` in Chrome on 13-16 beyond user reports.
- Argon2 and JPEG timings on a Pi 5. The 180-day Tailscale key expiry default.
- ZeroTier's licence.
- The Pi 5 or CM5 having no hardware H.264 encoder.
- All bandwidth numbers are from the simulated camera on a Mac. Real cameras have other control lists (the `camera` key's size), and the live JPEG's size depends on the picture.

## 6. Sources

- Cloudflare: [connection limits](https://developers.cloudflare.com/fundamentals/reference/connection-limits/), [error 524](https://developers.cloudflare.com/support/troubleshooting/http-status-codes/cloudflare-5xx-errors/error-524), [delivering videos](https://developers.cloudflare.com/fundamentals/reference/policies-compliances/delivering-videos-with-cloudflare/), [service-specific terms](https://www.cloudflare.com/service-specific-terms-application-services/), [tunnel downloads](https://developers.cloudflare.com/tunnel/downloads/), [tunnel tokens](https://developers.cloudflare.com/tunnel/advanced/tunnel-tokens), [remotely managed tunnels](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/configure-tunnels/remote-management), [Connect networks](https://developers.cloudflare.com/cloudflare-one/connections/connect-networks/), [Zero Trust free plan](https://blog.cloudflare.com/teams-plans), [WebSockets](https://developers.cloudflare.com/network/websockets), [WebSocket timeout thread](https://community.cloudflare.com/t/cloudflare-websocket-timeout/5865)
- Tailscale: [HTTPS certificates](https://tailscale.com/kb/1153/enabling-https), [serve](https://tailscale.com/kb/1312/serve), [tailscale up](https://tailscale.com/kb/1241/tailscale-up), [key expiry](https://tailscale.com/docs/features/access-control/key-expiry), [auth keys](https://tailscale.com/docs/features/access-control/auth-keys), [open source](https://tailscale.com/opensource)
- mDNS: [Android DNS resolver](https://source.android.com/docs/core/architecture/modular-system/dns-resolver), [Esper on Android .local](https://www.esper.io/blog/android-dessert-bites-26-mdns-local-47912385), [Microsoft: mDNS in the enterprise](https://techcommunity.microsoft.com/blog/networkingblog/mdns-in-the-enterprise/3275777), [Wikipedia: Multicast DNS](https://en.wikipedia.org/wiki/Multicast_DNS), [mdns-sd crate](https://crates.io/crates/mdns-sd)
- Browsers: [MDN secure contexts features](https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts/features_restricted_to_secure_contexts), [Chrome Local Network Access](https://developer.chrome.com/blog/local-network-access)
- Raspberry Pi: [Imager](https://www.raspberrypi.com/documentation/computers/imager.html), [cloud-init on Raspberry Pi OS](https://raspberrypi.com/news/cloud-init-on-raspberry-pi-os)
- Crates: [argon2](https://crates.io/crates/argon2)
