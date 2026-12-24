# Joined scope, two boxes: design note (2026-12-23, proposed)

> Extended to N heads and approved in [one-ui-and-heads-design.md](one-ui-and-heads-design.md). Its decisions win: the heads run in lockstep (no head focuses or sits out alone).

**Not approved, not built.** The owner (2026-12-23): for two telescopes on one mount, **two boxes, one per telescope** comes first, after the fleet. This note turns section 4 of `deep-sky-architecture-proposal-2026-12-14.md` (4.4 to 4.10) into a buildable plan, checked against `origin/main` (6aeca0bc) and the fleet slices F1 to F8 in this folder's README. The pictures are `06-joined-equipment`, `07-joined-monitor`, `08-joined-night` and the joined Glance in `09-phone`.

## 1. Who is master

**Box A, the box the mount is plugged into, is the master. It is fixed when B is joined, never elected.** A owns the mount, the plan run (`planrun.rs`, `night.rs`), the one guider, dither, flip, centring and park, and its own imaging camera (head A). **Box B owns only head B**: its camera, wheel, focuser, cooler and drive. B never moves the mount, has no plan of its own while joined, and refuses capture commands that do not come from A (a refusal by state, not by profile: it gets its own ADR as the exception to ADR 0021's rule). The page talks to A for everything that is control; it reads B's live picture and thumbnails **directly from B** with the fleet's per-box client (F5), so no picture crosses the link.

In All scopes the pair is **one card** (the A rig), with B shown as "head of Twin Askar"; B's own page says "Joined to garden-pi: controlled from there" and keeps Equipment, Settings and the file browser.

## 2. The link

**Discovery and pairing: the fleet's, not a second one.** A finds B in the fleet's nearby list (F4, `GET /api/boxes/nearby`, avahi `_skyctl._tcp`) or by a typed address; B's admin makes a pairing grant in Settings > Security > Add a device (`access/src/pairing.rs`: 6-digit code, 5 minutes, one use, burned after 5 wrong tries); the code is typed on A's page in **Equipment > Join a second telescope**. Two additions only:

- **A grant kind `link`** (today a grant always gives `device`). The admin on B picks "Join to another box's mount". `POST /api/auth/pair` then answers a token with the new role **`link`** (`sk_l_...`), stored hashed, revocable and listed in B's Security like any device.
- **A server-to-server call.** A's server calls B's `POST /api/auth/pair` itself and keeps the token in its own `auth` store (never in settings, never in the page). No CORS or CSP change is needed for the link; the fleet's peer-origin list (F2) is still what lets the page fetch B's pictures.

**The `link` role** maps to a new safety tag `link` in `api-routes.json`: the link socket only. It reads no file, cannot change security, settings or tokens, and is not above `device` for anything else.

**The socket.** `GET /api/link` on B, a WebSocket **dialled by A**; B holds one link at a time and accepts it only from the token it paired as its master. Messages as in section 4.4: `hello`/`welcome` (proto, box ids, A's term, B's epoch, B's devices), `clock.ping`/`pong` every 2 s, `lease` (10 s) with each ping, `node.status`, `event`, `session.*`, `expose.*`, `quiet.*`, `flip.*`, `estop`. Under 10 KB/s.

**Plain HTTP, and what protects it.** The LAN stays plain HTTP (8443 was removed). So the token **is never sent on the wire after pairing**: pairing also hands A a **link key** (32 random bytes) that both boxes keep in their `auth` store (file mode 600; unlike a token it cannot be kept only as a hash, because B must check with it); at each link open B sends a nonce and A answers `HMAC(link key, nonce, both box ids, term)`. Revoking the token deletes the key. A sniffer on the LAN learns no token and cannot replay an open. The messages themselves are not encrypted: they carry nothing secret (no frames, no site, no file paths), and the Host check, the one-link rule and the lease stay. What this does **not** stop is someone who can inject into an open TCP stream; the answers are a direct cable or a switch you own between the two boxes (recommended anyway for steady timing), or both boxes on their Secure address (HTTPS, ADR 0085). Through Tailscale it is encrypted by the tunnel. No interim or shared token ships (section 4.6 stands).

## 3. Dither, flip, autofocus: a head never exposes while the mount moves

The rule must hold even when the link is dead, so it cannot rest on messages arriving. It rests on **exposure grants**:

1. **B never opens a shutter without a grant.** A sends `expose.go {barrier_id, seconds, until}` where `until` is a deadline in B's monotonic clock (A converts with the measured offset and adds the uncertainty against B). B starts at once and **aborts its own exposure at `until`** if it has not ended (a margin of 2 s over the exposure). No grant, no frame.
2. **A never moves the mount while a grant is open.** Before a dither, a flip, a centring, a Go to or a park, A's runner (it already dithers and flips only between frames, `night.rs` `dither_once`, `night_flip`) waits until **both** its own frame has ended and B's grant is closed: by `expose.done` from B, or, when B is silent, by `until` passing on A's clock plus the clock uncertainty. Silence can delay a move by at most one exposure plus 2 s; it can never let a move happen under an open shutter.
3. **The quiet window.** `quiet.request {reason: dither|flip|centre|park|autofocus_b}` tells B to start nothing new; `quiet.end` after the settle. A flip runs as today on A (guiding stopped, flip, re-centre on A's camera, guiding recalibrated for the new side), then `flip.done` gives B the new pier side and turn for its headers and its picture's rotation (ADR 0048).
4. **Emergency stop** from either box or page: A stops the mount as a stop of its own (ADR 0030) and every open grant is aborted.

**Exposure lengths.** As drawn (`08-joined-night`), B follows A's seconds with its own filter, gain and count: both start on one barrier and end together, so a dither costs no idle time. If B's row has fewer frames, B simply gets no grant for the rest.

**Autofocus.** A's autofocus runs inside a quiet window for B (it does not move the mount, but its filter or focus change is A's only). B's own autofocus (its focuser) runs when A grants B a window `autofocus_b` between barriers; A skips one barrier for itself meanwhile, or exposes alone if the plan says so.

## 4. Clock agreement

Decisions never use wall clocks: the link measures the offset between the two monotonic clocks every 2 s to half the round trip (under 1 ms on a cable) and every deadline is converted with it. Wall clocks matter only for headers and file names: each frame carries `CLKOFF` and `CLKERR` (B against A at the start). At link open, if B's UTC differs from A's by more than 1 s **and B says it is not synchronised** (`timedatectl`), A offers to set B's clock from its own with the existing `PUT /api/box/clock` rules (only when unsynchronised, never during a recording). If B is synchronised and still 1 s off, the run starts and the notice says so. In the field with no internet, the two clocks agree with each other, which is all a pairing of files needs.

## 5. When something drops

| What | What happens | What you read |
|---|---|---|
| B or the network goes (A alive) | B's lease runs out; it finishes and saves its open exposure (within its grant), then takes nothing new. A goes on with head A and counts B's rows as not taken. Default by question 1. | "Head B (garden-pi-2) not reachable since 02:31. It keeps its frames; the plan goes on without it." Wait for B / Go on without B. |
| B comes back | New hello; A resends `session.context`; B joins at the **next** barrier, never inside one. A rebooted B continues its file numbers from its own manifest. | "Head B is back. It joins at the next exposure." |
| A goes (crash, power) | B: lease out, finishes its exposure, takes no new one. The mount keeps tracking. A's persistent run (ADR 0080) decides at restart as it does today; when it resumes it re-dials B. | Nothing until A is back. |
| Clock offset jumps | Decisions unaffected; header error and an event. | - |
| Someone else dials B | Refused while A's lease lives; B's admin can break the join. | "This box is joined to garden-pi." |

No free-run mode in the first version: a head without its master takes nothing (frames that may have been trailed by a dither are worth less than a clean gap).

## 6. One guider

The guider stays on A, with A's guide camera (ADR 0083 role `guide`) and its calibration, backlash and Guiding Assistant work unchanged. B has no guider and no guide camera role while joined. Guide RMS over each of B's frames comes back to B in the answer to `expose.done` and goes into its header. A guide camera plugged into B is not supported (that is topology A, deferred).

## 7. Files stay local, with a shared group id

Each box writes its own frames on its own drive; nothing crosses the link but metadata (section 4.8). A issues the ids at `session.begin`: `session_id` (`SESSNID`), `plan_id` and hash (`PLANID`), and per exposure the `barrier_id` (`SYNCGRP`), `dither_index` (`DITHIDX`), `flip_seq` (`FLIPSEQ`); every box adds `BOXID`, `HEAD` and the clock keys. The file name carries the group: `M31_Ha_300s_g0042_A_<local time>.fits`. Each box keeps `session.json` and `frames.jsonl` beside the frames, and `GET /api/library/sessions/<id>/frames` (tag `read`) lists them. The Review page (`08-joined-night`) asks each box directly and joins on `(session_id, barrier_id)`; downloads go to each box. None of these keys is written today (checked: no `SESSNID`, `BOXID`, `SYNCGRP` on main); the single-box keys land first, in J2.4.

## 8. Slices

S under a day of agent work, M a few days, L a week or more. All after the fleet's F2, F4, F5; none touches `engine*` (the runner and the link live beside `night.rs`; B's frames are the engine's own still commands).

| # | Pull request | Size |
|---|---|---|
| J2.0 | ADR: the link, the `link` role and tag, the head's refusal by state, exposure grants | S |
| J2.1 | Link pairing: grant kind `link`, `sk_l_` tokens, the server-to-server pair call, the HMAC open, Security lists it; tests for replay, revoke, wrong box | M |
| J2.2 | `/api/link` and A's dialler: hello, clock ping, lease, `node.status`, events with `source`; `instrument.nodes` in A's status | M |
| J2.3 | Two simulator servers on two ports and a link shaper (delay, loss, partition, kill), `scripts/sim/joined.sh` | M |
| J2.4 | Session ids and the group keys in FITS and `frames.jsonl` (useful on one box too), the library listing route | M |
| J2.5 | B as a head: grants with self-abort, quiet, `flip.done`, refusal of other commands, resume of file numbers | L |
| J2.6 | A's runner: barriers, the wait before every move, the drop table, Wait for B / Go on without B, B's autofocus window | L |
| J2.7 | The joined UI as drawn: Equipment join card, Monitor Together lanes, per-head Sequence rows, Review by group, joined Glance | L |
| J2.8 | Assertions on the journals: no move under an open grant across 1 000 shaped runs; manifests join with no orphan | S |

About 5 to 6 weeks of agent work, close to the 4 to 5 person-weeks of 2026-12-14.

## 9. Hardware to test it

- **A second box**: a Pi 5 (or a mini PC) with its own capture drive, on the same LAN; camera on one blue USB port, drive on the other (#105).
- **A second camera** with a lens or a small tube. For the first night a second scope on a side-by-side bar (two small refractors balance better than anything next to the C11); for the bench, B's camera pointing at nothing is enough.
- The **mount and guide camera on box A** as today (AM3 or HAE69C).
- **An Ethernet cable or a small switch** between the boxes, and power for both.
- **A daytime bench test needs no sky**: A slews and dithers the real mount while B takes dark frames; the journals prove no frame was open during a move. Then pull B's cable and A's power once each.

## 10. Questions for the owner

1. **When B drops during a night**, go on with A alone (recommended, and offer "Wait for B") or pause the whole run until B is back?
2. **The link on plain HTTP**: token never on the wire (HMAC at open), messages unencrypted on your LAN. Enough (recommended), or must the joined link require a cable, the Secure address or Tailscale?
3. **B's clock**: may A set B's clock from its own when B is not synchronised (recommended, same rules as the phone today)?
4. **No free-run**: a head without its master takes nothing (recommended), rather than going on alone and marking frames that a dither may have trailed?

## Decisions (2026-12-23)

- If box B or the network drops: A goes on alone and offers "Wait for B".
- A plain-HTTP link is enough (the token never travels after pairing).
- A may set the clock of B when B is not synchronised.
- A head without its master takes nothing.
- Build order: after the fleet. Not built yet.
