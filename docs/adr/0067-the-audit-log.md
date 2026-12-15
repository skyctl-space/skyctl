# 0067. The audit log: security records kept apart from the journal

- Status: Proposed (nothing is built; the code comes with the setup track, slice 2)
- Date: 2026-12-15
- Refines: [0054](0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md) (the journal), [0057](0057-the-box-never-depends-on-a-connected-client.md) (the reserved `actor` and `audience`)
- Related: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md), [0066](0066-a-lost-password-is-reset-by-someone-at-the-box.md)

## Context

Once several people and devices can act on a box, the owner needs to know who moved the mount, who deleted files, who signed in and when a
password, a token or remote access changed. The operational journal (ADR 0054) is the wrong place: it may drop a line under load (its
writer must never slow the capture), ages out of its ring, is capped at 20 MB a day and is read by every signed-in device. An audit record has the
opposite needs: never dropped, kept by age, read by the admin only, and allowed to hold what a device should not see (a source address,
another token's label).

## Decision

1. **A separate store.** `/var/lib/skyctl/audit/` on the internal disk (never the removable capture drive), JSON lines, one file per local
   day (ADR 0031: names local, times inside UTC), owned by `skyctl`, 0600. Kept 90 days or 5 MB, whichever comes first, oldest day removed
   first. Its own sequence numbers, separate from the journal's.
2. **Written from the HTTP side, never from the engine.** The handlers and the access middleware write it, and the write completes before
   the answer is sent, so a record is never dropped; the engine thread never writes it and never waits for it. Its own decisions are
   already in the journal.
3. **What is logged.** Every request tagged `moves`, `destructive`, `settings` or `security` from a session or token, with the actor
   (`{kind: session | token | open, id, label, role}`, never the secret), the route, the request id (ADR 0057), the source address and
   the outcome (accepted, refused, the status code). Sign-ins succeeded and failed (failures aggregated: "12 failed sign-ins from one
   address in 5 minutes"), sign-outs, password set, changed, imported (ADR 0064) and reset (ADR 0066), pairing codes made, used, expired
   and closed, sessions and tokens created and revoked, remote access and tailnet mappings changed, and a corrupt `auth.json`. `read`
   and `debug` requests are not logged. While the box is open the moves and settings are not logged per request (there is no actor to
   name); security changes are.
4. **No secrets, ever.** No password, hash, session or token secret, pairing code or secret, reset code or cookie value goes into the
   audit log, the journal or any other log line. A test pins it.
5. **Read by the admin only.** `GET /api/audit?since=` (tag `security`, Admin) answers in the journal's shape (ADR 0054). The Security
   page shows it. Each record gets a one-line mirror in the journal (`security.*`, readable by every role, no address, no label) so the
   status-bar message and, later, the fleet view see that something happened without the detail.
6. **Kept out of diagnostics.** The diagnostics collector never reads `auth.json`, `reset-code.json` or `audit/` (a test in
   `scripts/test_skyctl_diag.py`, and the privacy canary).

## Alternatives considered

- Security events in the journal. It drops and ages out by design, and every signed-in device reads it.
- The system journal (`journald`). Shared with every service, rotated by the system, readable by `adm` group members, and not served
  over the API.
- A database. One more dependency for a few thousand lines a year.

## Consequences

The owner can answer "who did that?" from the Security page. A write blocks one HTTP request for one small file write; it never touches the
capture. 5 MB holds far more than a season of normal use; a box under attack is protected by aggregating failures, and the cap removes the
oldest day first, so the newest records are always there. The audit log holds source addresses, which is personal data on a shared box:
it is Admin-only, kept 90 days at most, and excluded from diagnostics bundles.
