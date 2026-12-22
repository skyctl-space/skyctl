# 0070. Go to a coordinate: the server is the authority

- Status: Proposed (design only: this record changes no engine code; the code that follows is milestone I2 of the sky plan, and the page, I3)
- Date: 2026-12-16
- Amended: R5's sentence on a run by [0082](0082-a-run-from-a-plan-moves-the-mount-on-its-own-record.md) (2026-12-20): a run from a plan has its own record and the unattended rules in place of a dead-man lease; a list still never moves the mount
- Related: [0021](0021-use-profiles.md) (profiles adapt, the API refuses nothing because of one), [0030](0030-confirm-our-own-stops-never-interfere.md), [0031](0031-name-files-in-local-time.md), [0053](0053-translate-the-interface-by-key-and-let-the-server-send-keys.md) (the server sends keys), [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) to [0067](0067-the-audit-log.md) (who may call what, the audit), [0068](0068-the-engine-is-split-by-moves-first.md) (the engine move window), [0071](0071-framing-angles-and-parity.md)

## Context

The sky (a map, a search, lists, objects the person typed or imported) lets a person point the telescope at a **coordinate** instead of at the Sun, the
Moon or a planet. Until now the only Go to is `POST /api/mount/goto` with a named body, and the server knows where the body is. A coordinate is
different in four ways:

1. **A name is not a coordinate.** An imported or typed object can carry any name ("M 31", "Vega") and any coordinates. A CSV from a forum can hold a
   row called "M 31" whose position is three degrees from the Sun in the season it was written for. The person searches "m31", taps the first hit,
   reads "Go to M 31?" and confirms. Between the file and the mount there is only a dialog drawn by the browser.
2. **The page is not the authority.** A stale tab, a script, an agent, or script injected into the page can send the same request. Whatever the page
   decides (a confirmation, a warning) the server must decide again, from its own data.
3. **The Sun.** A telescope without a solar filter swept within a few degrees of the Sun is the one unrecoverable mistake of this program. The Sun guard
   exists for the planets and the Moon; the coordinate Go to is a new door to the same place.
4. **Free text.** The sky brings the first text that other people wrote that is shown to the person, stored, exported and put in logs, and a wasm
   module. Script on the box's origin can call `POST /api/mount/goto`: text must never become markup.

The review of the sky integration (`security-review-sky-integration-2026-12-16`, findings F1 and F2) asked for these rules to be written before any list
or import code exists. This record is that, and it is the contract the engine work (I2) and the page (I3) are tested against.

## Decision

### The rules of a Go to a coordinate (R1 to R7)

**R1. Coordinates are the authority, and the server computes them.** `POST /api/mount/goto` gains two ways to name a target, besides `target`
(a body, unchanged):

- `object_id`: `dso:`, `star:` or `body:` ids of the bundled catalogue, and `user:<uuid>` for a person's own object. The server looks the position up
  itself (the catalogue, or its own stored object, precessed to now) and **ignores any coordinate in the request**; when the request also carries
  `coords` that differ by more than one arcminute it is refused (`400`, a key), not silently corrected.
- `coords` `{ ra_hours, dec_deg, epoch: "j2000" }` with an optional `name`: only for "Go to this point" (typed coordinates, a spot on the map). It
  carries no `object_id`.

A request with both or neither of `target`, `object_id`, `coords` is refused. `name` is shown, journaled and put in `status.goto.name`; when an
`object_id` is known the server takes the name from its own data, and any name is cleaned and capped (rule T1) first.

**R2. The Sun guard is the server's, and covers every source that is not the Sun.** A target whose centre is less than 15 degrees from the Sun, while the
Sun is above the horizon, is refused whatever it is called and wherever it came from: a catalogue object, a person's object, a list item, an imported
object, a typed point, a planet or the Moon (a daytime Go to Venus can end beside the Sun; the existing body Go to gets the same guard in I2, with a
test), and anything added later (comets, satellites). The Sun itself (`target: "sun"`, `body:Sun`) goes through the solar Go to path and never through
coordinates; a coordinate that is the Sun's own position is a coordinate near the Sun, and is refused like any other. The 15 degrees and the horizon
test are the engine's existing numbers for the planets; this record adds no new threshold.

**R3. An override is for one request and is never stored.** `allow_near_sun` and `allow_below_horizon` are never a field of a list, an object, an import
file, a saved target, a plan or a template; a store or an import that meets one drops it (and counts the drop). A replay of a request (the idempotency
layer) returns the stored answer and never runs the move again.

**R4. An override of the Sun guard needs a one-use ticket the server issued.** The refusal of a near-Sun Go to carries `near_sun: { ticket,
expires_s: 60, separation_deg }`. A request with `allow_near_sun: true` is refused unless it carries `near_sun_ticket` for **the same target**: the
ticket is bound to the resolved coordinates (to the arcminute) and to the mount, lives 60 seconds, is used once, is kept in memory only (never written,
never in a status, a log or a journal) and at most eight are outstanding. A blind single request (a script, a stale tab, an agent's mistake) can then
never carry the override. `allow_below_horizon` stays a plain per-request field (it is not an exposure to light), also never stored (R3).

**R5. One press, one move; no route moves the mount from a list.** No route takes a list id (or a plan, a tour, a queue) and moves the mount.
Setting the "next" item of a list moves nothing. "Run the list" is not built without its own record, a dead-man lease, and no Sun override at all. *(Amended 2026-12-20 by [0082](0082-a-run-from-a-plan-moves-the-mount-on-its-own-record.md): for a run from a plan, the run's own record and the unattended rules replace the dead-man lease; a list of targets still never moves the mount.)* A
route-table test (`no_route_that_moves_takes_a_list`, in this pull request) fails when a route tagged `moves` names a list or the sky store in its path,
or when a route under `/api/sky/` is tagged `moves`; I1 and I2 add the matching test of the request bodies. A Go to is always `POST /api/mount/goto`,
once per confirmation.

**R6. The confirmation shows where, not only what.** For a person's object, for an imported item and for typed coordinates the confirmation shows the
coordinates, the altitude now, the separation from the Sun in degrees and the words "your own coordinates" (a key). A person's object whose name
matches a bundled object's name or designation is marked as such, in the row and in the confirmation ("M 31 (yours)"). All of these numbers are the
server's (`check_only`, below), never the page's own arithmetic.

**R7. A bundled object outranks a person's object of the same designation.** Search ranks an exact designation match of the catalogue before any user
object that copies it; the server's search is the one the page uses (no second ranking in the page).

### `check_only`: the server says what it would do, and never moves

`POST /api/mount/goto` accepts `check_only: true`. The server runs **every rule of the Go to** (resolve the target, the Sun guard, the horizon and the
limit, the mount's state, a recording, the clock, whether tracking is on, whether a flip follows) and answers; it **never moves the mount, sends no
mount command, changes no state** except that it may mint a near-Sun ticket (R4). The answer:

```json
{ "would": "go" | "flip" | "refuse",
  "kind": "ok" | "flip" | "user" | "limit" | "trackoff" | "leave" | "sun",
  "reason_key": "...", "reason": "...",
  "ra_hours": 1.564, "dec_deg": 30.66, "separation_sun_deg": 124.0, "alt_deg": 58.0, "below_limit": false,
  "turn_deg": 14.0, "ends_tracking_on": true,
  "near_sun": { "ticket": "...", "expires_s": 60 } }
```

`kind` is the confirmation's kind (the head, the red button's words and how long it takes to arm come from it), so the page never guesses it; `reason_key`
is a message key (ADR 0053). The ticket appears only in a `refuse` for the Sun. The route keeps the tag `moves` (a `check_only` request is judged as
the route is, never lighter), is audited like any `moves` request, and is **not** idempotent-replayed. The real request is judged again in full:
nothing a `check_only` said is trusted by the real one (a ticket aside, which the server itself issued).

### What the page may be, and how text is kept (T1 to T3)

The coordinate Go to makes script on the page a motion hazard, so the page and the text it shows are constrained here, in the same pull request as
this record:

**T1. One `clean_text()` for every text that somebody else wrote** (`skyctl_core::text`): control characters and NUL are removed, so are the
bidirectional controls (U+061C, U+200E/F, U+202A to U+202E, U+2066 to U+2069), zero-width characters (U+200B to U+200D, U+2060, U+FEFF) and tag
characters; every kind of white space (U+2028 and U+2029 included) becomes one space, runs collapse, the ends are trimmed; the length is capped in
characters and in bytes (`TextLimit::NAME` 120 characters, `NOTE` 500, `LABEL` 64) without cutting a character. It is idempotent, changes no letter and
panics on nothing. Every store and every import path calls it before it keeps a name, a note, a label or a column, and again when it reads a file the
box did not write. It is not wired into any route yet; the sky routes of I1 and I8 are its first callers.

**T2. No HTML sink in `web/src`.** `innerHTML`, `outerHTML`, `dangerouslySetInnerHTML`, `insertAdjacentHTML`, `document.write`, `srcdoc`, `eval`,
`new Function`, a string `setTimeout` and a `javascript:` literal fail CI (`web/scripts/check-html-sinks.mjs`). A line that truly needs one is listed
in the script's allow-list with its file, the sink and the reason no person's text can reach it; the list is empty today and an entry that matches
nothing is an error. The translation helper `rich()` already puts parameters in after the tags are parsed, so a name passed as `{name}` cannot become
markup; this rule keeps it so.

**T3. A Content-Security-Policy, `nosniff`, `no-referrer` on every answer** (`crates/server/src/webheaders.rs`, the outermost layer of the router):
`script-src 'self' 'wasm-unsafe-eval'` (the one place wasm may compile; no inline script, no `unsafe-eval`), `connect-src 'self'` (same host:
`fetch` and the WebSocket), `img-src 'self' data: blob:` (the stream, the stylesheet's own `data:` pictures, the QR code), `style-src 'self'
'unsafe-inline'` (the page's inline `style` attributes), `object-src 'none'`, `base-uri 'none'`, `frame-ancestors 'none'`, `form-action 'self'`, and
`X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`. **No other host is named**: the server is the only party that
talks to the internet (imagery, packs, later data), and the policy enforces that decision. The API description page (`/api/docs`) has one inline script
and style of its own, a static file of ours, and gets its own narrower policy (`default-src 'none'`). A browser test (`web/e2e/csp.spec.ts`) opens every
main screen and every Settings section and fails on any violation; when a page needs something new, the policy is widened by name in that file's
company, never with a wildcard.

### Not decided here

- Nothing of the engine: the fields, the `Command`, the ticket store and the verdict are written in I2, after the engine's move window (ADR 0068).
- The sky store, the import format and the routes under `/api/sky/` (their own record, with the reader's caps and the revision rules).
- Whether a person with a solar filter may be allowed more (a filter profile): not now; the ticket is the only way past the guard.

## Alternatives considered

- **The page asks, the server obeys.** The first design: the browser draws the confirmation and the server runs the request. Rejected: R1 to R4 exist
  because the page is the one thing a hostile file, a stale tab or a script can imitate.
- **A permanent "I have a solar filter" setting.** Rejected for the Go to: a stored override is exactly what R3 forbids; the ticket costs one tap.
- **`GET /api/mount/goto/preview` instead of `check_only`.** Rejected: one place that judges a Go to, one set of rules, no second copy that drifts. A
  `check_only` of the real route is judged as the route is.
- **CSP with `ws: wss:` in `connect-src`.** Rejected: it allows any host. `'self'` covers the same host's WebSocket in current browsers (CSP level 3);
  a browser that does not match it (Safari before 15.4) would lose the live status, which is why the measurement test runs the real WebSocket.
- **Sanitising on display only.** Rejected: names reach logs, exports and notices that are not the page; one function at the door is cheaper than one at
  every window.
- **NFC normalisation inside `clean_text()`.** Wanted by the review, deferred: it needs a Unicode table the workspace does not carry (a new
  dependency); the rest of T1 does not wait for it.

## Consequences

- Easier: the page's confirmation is built from the server's verdict and cannot drift from it; an imported file can never carry a way past the Sun
  guard; an agent cannot slew near the Sun with one request.
- Harder: every Go to near the Sun costs two requests and a visible tick; a new page feature that needs a third-party script, a font or a picture from
  elsewhere must change the policy in the open.
- To watch: the CSP on a browser we did not measure (the policy test runs Chromium only); the WebSocket under `connect-src 'self'` on old Safari; a
  future tooltip or chart library that writes `innerHTML` (the check will say so).
- Tests this record promises, written with the code: `a_list_item_near_the_sun_is_refused_whatever_its_name` (14.9 degrees refused, 15.1 accepted, Sun
  down accepted, for `coords`, a person's object and a list item), `an_override_without_its_ticket_is_refused`,
  `client_coordinates_for_a_catalogue_id_are_ignored`, `a_check_only_never_moves`, `a_daytime_go_to_venus_beside_the_sun_is_refused`.

## Addendum, 2026-12-22: the one extra `connect-src` host is the box's own secure address, by name

The Secure address page (ADR 0085, H5) fetches `https://<id>.skyctl.link:<port>/api/hello` from the plain http page. `connect-src` therefore adds exactly that origin, built per answer from the live secure-address state (`SecureName::csp_origin`): only while the feature is on and the box has a registered name and a listener port, never a wildcard (`*.skyctl.link`), never another box's name, and a name that is not a plain host name in `skyctl.link` is dropped. With the feature off, the policy has no `skyctl.link` at all.
