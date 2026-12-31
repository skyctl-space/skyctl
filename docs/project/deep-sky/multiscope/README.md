# Deep sky: several telescopes (fleet and joined scope), mockups of 2026-12-23

**Decisions of the owner, 2026-12-23:**

- **The fleet** (several independent telescopes, pages `02` to `05` and the fleet frames of `09`): build now, **ship after the first deep-sky release**, first behind its own flag (removed 2026-12-31: always there, labelled Beta), with no change for a single box when off.
- **Trust between boxes:** typing the second box's 6-digit code on the first box's page allows that page's origin on the second box, tied to the key and removed when the key is revoked.
- **Watch only** stays greyed (later).
- **The joined scope** (pages `06` to `08`): the setup to build first is **two boxes, one per telescope**; its screens are not built by the fleet work.

The text below is the proposal as it was drawn; where it recommends something else, the decisions above win.

This folder recovers what was decided and drawn on 2026-12-14 and redraws it in the approved 2026-12-22 language.

Static, self-contained HTML: iPad landscape 1180 x 820, one laptop 1280 x 800, three phones 390 x 844; night and strict red (button at the foot of each page, or `#red`). Dashed ember outlines mark what is new. Open `index.html`; screenshots are in `shots/` (`*-red.png` for the fleet, the joined Monitor and the phones). `python3 gen.py` writes the pages from the approved parts (`../visual/lib.py`); `node shots.mjs` takes the pictures (Playwright from `web/`). Nothing here is product code. **All boxes, rigs, times and frames are invented.**

## 1. What was recovered

| Date | Source | What it says |
|---|---|---|
| 2026-12-14 | `deep-sky-idea-2026-12-14.md` ("Several scopes at once") | Two modes: a multi-headed scope (several boxes as one instrument) and several independent scopes on one dashboard. |
| 2026-12-14 | `deep-sky-architecture-proposal-2026-12-14.md` rev. 3, section 4 | **Owner's order: one box, then the fleet of independent scopes (possibly at several sites), then a guide box only if still wanted, then joined heads only if hardware appears; never a Pi per device.** The joined design (4.2 to 4.10) is a design appendix: master owns mount, sequence, guide loop, dither, flip and clock; heads never move the mount; one WebSocket link dialled by the master; exposure barriers and quiet windows; a failure table; no interim link token. |
| 2026-12-14 | same, 4.1 and 4.8 | **Every box records locally, the user collects from each box.** Boxes share ids (session, barrier, dither) so a tool pairs the files; nothing crosses the link but metadata. |
| 2026-12-14 | same, section 5 | Across scopes **the page aggregates**, connecting to each box directly with a token per box; a glance object; the fleet list lives on the device; the security edges (origins, pinning, epoch in requests). |
| 2026-12-14 | `deep-sky-architecture-review-2026-12-14.md` finding 1 | The order above, and the fleet's real prerequisite is the security stages. |
| 2026-12-14 | `deep-sky-ui-top-level-2026-12-14.md` section 5, and `deep-sky-ui-review-2026-12-14.md` (F44, F61g, F61r, F86) | Fleet dashboard, phone glance, switcher, joined topology, a lost node; review: the fleet is not a rail item, reconnection rules, a fleet action must name its box, a wrong-scope action is the worst mis-tap. |
| 2026-12-14 | `event-system-and-security-2026-12-14.md` | `box_id` in the welcome and in `/api/events`, epoch and gap, severity and class for a dashboard's alert column. |
| 2026-12-21 | `mockups-deepsky-cohesive-2026-12-21/14-settings`, phone | Settings drops "Scopes" until the fleet exists; the phone has a Scopes tab. |
| 2026-12-22 | `mockups-deepsky-visual-2026-12-22/02-topbar` (approved) | With two boxes the rig name gets a border and a chevron and opens the switcher. |

**The earlier mockups exist and were found.** They are frames of the private design canvas "SkyCtl deep-sky UI: top level" (claude.ai artifact `5LWxh2ZTXasRSdvwARJuMH`, owner only, not in the repository): **Fleet-Desktop, Fleet-Phone, Scope-Switcher, Joined-Topology, Joined-Degraded** (beside the shell, remote seat and mode-choice frames). In words: five generic cards (kind and link chips, target and step, last still, RMS sparkline, sensor, sky, worst alert, Open / Pause), an alerts column; a phone list by need; a joined topology of three boxes (master, imaging head, guide head) with storage, clock offsets and a sync-group table; a lost guide head with three choices. `01-recovered.html` lists them and what changes.

## 2. The idea, redrawn

| Page | What it shows | Changes from the 2026-12-14 frames |
|---|---|---|
| `01-recovered` | The table above and the old frames in words. | - |
| `02-fleet-ipad` | **All scopes**: a card per scope with **its rig drawing**, the last frame with its age, what it takes now, guiding RMS as the one big number with its sparkline, sensor and drive, **tonight's strip** (numbered target bars, flips, hold, now), the sentence that matters, **Open**. Needs you first; an offline box is a dimmed card that says what it said last; the solar box is a line. Alerts of all boxes on the right. Red theme shot. | Generic rows become the rig drawing and the strip; **no Pause on the card** (F61r, F86): rescue is in the scope's own run bar and Glance, which name it. No rail, no run bar: this screen is above the workspaces. |
| `03-fleet-laptop` | The same cards in a row, and **Tonight, every scope**: one lane per scope on one time axis (the Logs lane style) with flips, the "needs you" mark and the hatched plan of a box not heard from. | New: the owner likes timelines; two flips at once or a silent box show as shapes. |
| `04-switch` | The approved rig-name switcher with all scopes (state word, box, small drawing), All scopes, Add a scope; a chip when *another* scope needs you. Second frame: a confirmation that names the scope in title and button ("Park C11"). | The switcher is the approved top bar, not a new control. |
| `05-add-scope` | Three steps on the page you use: **find** (boxes this box hears on the network, an address or a Tailscale name, a QR), **pair** with the 6-digit code from the other box's Settings > Security > Add a device (Watch and drive / Watch only), **done**. | Reuses the built pairing; no origin is ever typed. |
| `06-joined-equipment` | **Two tubes on one mount**, drawn from the approved parts; every device carries the **letter of its box** (A, the master, in ember). The Joined card: two boxes, cable 2 ms, clock offset, who owns what, each box's drive. Second frame: **two cameras on one box**, the same drawing with no box letters. | The topology diagram becomes the rig drawing. The guide box (topology A) is left out: deferred by the owner. |
| `07-joined-monitor` | Two pictures (head A Ha, head B OIII) and **Together**: both cameras' exposures as lanes, guiding, mount; **each dither is a hatched window across both lanes** from "both closed" to "settled". Second frame: box B stops answering; its picture dims with the time of its last frame, its lane shows what is not taken, the run bar and the Boxes card say what happens and offer Wait for B / Go on without B. | The sync-group table becomes a time line. |
| `08-joined-night` | Sequence: **a row per head** in each target (B follows A's seconds, its own frames and gain). Review: **frames by group** as paired thumbnails (A over B, dotted line at each dither, a hatched "not taken"), the group table, and **Where the files are** with a download per box and the night's list (JSON). | - |
| `09-phone` | Scopes tab (by need), C11's Glance from the alert (Stop motion, Pause, Skip target, More), the joined Glance with both heads and both last frames. | - |

## 3. Note: what the server and security need

**The model.** The page is served by one box (the home box) and talks **directly to every other box** with a key per box kept on the device. No box aggregates, none holds another's password, none is a single point of failure. Plain HTTP on the LAN with the box password (or Tailscale for another site); the joined scope's link is box to box and is a separate, later piece.

### Already built that helps (checked on `origin/main` 99338d6d)

- **Identity:** `GET /api/hello` is public and answers `{box_id, name, version, api, mode, setup, auth, ports}` with `Access-Control-Allow-Origin: *` (`boxinfo.rs`), so any page can ask who a box is before pairing. `box_id` (`b_...`, `journal::new_id`) is in the journal and in `/api/events` pages.
- **Catching up:** the journal's `epoch` changes at each start, `GET /api/events?epoch=&since=` answers a gap (ADR 0054): a per-box reconnect needs nothing new.
- **Access (crate `skyctl-access`, ADRs 0064 to 0067):** argon2id password and sessions; **bearer tokens** (`sk_d_...`, role device, stored hashed, revocable, "last address"); **pairing by a 6-digit code or QR** (`POST /api/auth/pairing` on the box, `POST /api/auth/pair` is public and can answer a token instead of a cookie); **one-use 30 s tickets** for the WebSocket and the live view (`POST /api/auth/ws-ticket`); a **CORS allowlist** of page origins (`GET/PUT /api/security`, at most 20; preflight answered only for a listed origin; `Allow-Credentials` never sent, so cookies never cross origins); a **Host check** against DNS rebinding; **CSRF** refusal of a foreign `Origin` (and `null`) with a cookie; idempotency keyed by caller; the audit log; rate limits.
- **Roles:** `Device` and `Admin`; `Observer` is reserved for this work (ADR 0065: "a new value and a change of `min_role`").
- **Discovery:** the box announces `_skyctl._tcp` with box id, name, version, mode, auth and port through avahi (`announce.rs`, ADR 0063). Listening is not built.
- **Remote:** Tailscale through a loopback listener that always authenticates (ADR 0069); the Secure address (ADR 0085) gives a box an HTTPS name.
- **CSP and safe text:** `connect-src 'self'` (+ the Secure address), no HTML sinks, `clean_text` (ADR 0070).
- **Web shell:** a `fleet` route, and placeholder panels `fleet` ("All scopes"), `alerts` and `topology` are registered (`web/src/deepsky/panels.tsx`, `Shell.tsx`).
- **Second camera:** ADR 0083 gives cameras a role (`main`, `guide`) on one box with their own thread; a `main2` role is the natural third.

### What is missing

1. **CSP on the home box.** The page must reach other boxes (`fetch`, WebSocket, live-view and thumbnail images), so its `connect-src` and `img-src` must name each paired box's origin. No wildcard (ADR 0070 rule), so the home box keeps a short **list of peer origins** (origins only, never tokens), added when a scope is paired from its page and removed with it.
2. **Cross-origin pairing on the other box.** Today the pair call from another origin fails its preflight unless an admin listed that origin first. Proposal: `/api/auth/pair` answers the preflight for any origin (it sets no cookie cross-origin, is rate limited, and the code is the secret) and, on success, **adds the caller's `Origin` to that box's allowed origins, bound to the token** (revoking the token removes it). `null` stays refused.
3. **Observer role** (Watch only): the enum value, `min_role` for `read`, and a test that the status served to it drops anything private (site, serials, paths).
4. **`GET /api/glance`** (tag `read`) and a `rate: "glance"` on the WebSocket: one small object (state, target, step, progress, ends at, guide RMS, sensor, drive, the worst alert, the night's bars, the last frame's URL and age, epoch, head). The full status at up to 7 a second from five boxes is too much over Tailscale.
5. **Nearby boxes:** `GET /api/boxes/nearby`, the home box browsing `_skyctl._tcp` through avahi (a browser cannot browse mDNS).
6. **Mixed content:** a page on an `https` Secure address cannot call `http` boxes. A fleet from an HTTPS page needs every box on HTTPS (its Secure address or its Tailscale name); the add flow says so instead of failing.
7. **Chrome Local Network Access / Safari:** a page on a private address calling another private address is expected to pass without a prompt; this is unverified and goes on the hardware checklist (Chrome on a laptop, Safari on an iPad).
8. **The web fleet store:** per origin in IndexedDB `{box_id, name, origins[], token, role, last_seen}`; before sending a token, check `box_id` in the hello (an honest-mistake guard, not proof; pinning stays a security-stage item); reconnection per F44 (the home and the focused box retry with backoff, the others on visibility or a Reconnect button).
9. **Joined scope, two cameras on one box:** a `main2` camera role, the run document's per-head rows, "both start together, one dither, one flip", a per-camera folder; FITS keys for the group (`SYNCGRP`), head and box (none of `SESSNID`, `PLANID`, `BOXID` is written today). Needs an owner exception for `engine*` (as G3 had).
10. **Joined scope, two boxes:** the link of section 4.4 (`/api/link`, lease, clock ping, `expose.*`, `quiet.*`, `session.*`, `flip.*`, `estop`), a `link` role and tag, the head's refusal of commands not from its master (an ADR, it is a state-based refusal), the failure table, a multi-process simulator with a link shaper.

### Slicing (S under a day of agent work and a short review, M a few days, L a week or more)

| # | Pull request | Size | Needs |
|---|---|---|---|
| F1 | Server: `GET /api/glance` and the glance rate on the WebSocket; OpenAPI and api.md | M | - |
| F2 | Server: cross-origin pairing (preflight, origin bound to the token) and the home box's peer-origin list feeding the CSP; tests for `null`, revocation, a wildcard never written | M | ADR addendum to 0065/0070 |
| F3 | Server: Observer role and the redacted status, with its test | M | - |
| F4 | Server: `GET /api/boxes/nearby` (avahi browse behind the `Publisher`-style seam, a fake in tests) | S | - |
| F5 | Web: the fleet store and the per-box client (hello check, token, ticket, epoch, reconnect) | M | F1, F2 |
| F6 | Web: All scopes (cards with the rig drawing, strip, last frame), alerts merge, laptop lanes | M | F5 |
| F7 | Web: switcher in the rig name, Add a scope sheet, scope-named confirmations, phone Scopes tab and Glance | M | F5 |
| F8 | Tests: two simulator servers on two ports (`scripts/sim/fleet.sh`), Playwright fleet spec on phone and desktop | S | F6, F7 |
| J1 | Two cameras on one box: `main2` role, per-head rows in the run document, together start / dither / flip, FITS group keys, Equipment and Monitor as drawn | L | owner exception for `engine*`; ADR |
| J2 | Two boxes: the link (A/B of section 4.4), failure table, multi-process simulator and shaper; then the joined UI | L + L | security stage done; hardware to test |

The fleet (F1 to F8) is roughly 2 to 3 weeks of agent work, close to the 2026-12-14 estimate of 2 to 3 person-weeks, now that the security stages it waited for are built. J1 is about 2 weeks; J2 was estimated at 4 to 5 person-weeks plus 4 to 5 for the heads.

## 4. Questions for the owner (with recommendations)

1. **Release 1?** The first deep-sky release was set to "only the fixes and the agreement test". **Recommend:** build the fleet (F1 to F8) now behind `SKYCTL_DEEPSKY` and ship it in the release **after** the first deep-sky release; the joined scope is not in release 1.
2. **Which joined scope first?** **Recommend: two cameras on one box (J1) first.** It needs no link, no pairing and no clock agreement, and is what a dual rig on a Pi 5 or a mini PC is (one camera per blue USB port: the #105 lesson). Two boxes (J2) stays designed only, as the owner decided on 2026-12-14, until a second box and rig are on the table.
3. **Trust between boxes:** may pairing from another box's page **add that page's origin to the paired box automatically**, bound to the key it gets (removed when the key is revoked)? **Recommend yes:** the alternative is an admin typing `http://garden-pi.local:8080` into Security on every box, which nobody will get right.
4. **Watch only (Observer) in the first fleet?** **Recommend: not in F1 to F8;** pair as Watch and drive (the built Device role), show Watch only greyed with "comes with guest access", and build Observer with the open-observer work the owner placed after the fleet (owner-questions 2026-12-14).

## Data

Invented throughout: boxes `garden-pi`, `garden-pi-2`, `garden-pi-3`, `dome-nuc`, `club-roof`, `sunpi`; rigs C11, Twin Askar (two 80 mm tubes, two ASI2600MM, one AM5, ASI462MM guide camera), Askar V80, Newton 200, Lunt 60; the night of 2026-12-23 with "now" at 22:31. No site, serial number or real address.

## Part 2 (2026-12-23 evening): one page for two scopes, and N heads

The owner's two use cases (manage two independent scopes from one page; a multi-head mount with a box per OTA, e.g. three) on **one model** (box, head, scope, master, night; rights `watch`, `manage`, `link`), with what had to change before the fleet merged (slice M0, built). Design: [one-ui-and-heads-design.md](one-ui-and-heads-design.md). Pages `10` to `16` (`python3 gen-manage.py`, with `SKYCTL_DS=<docs/project/deep-sky on main>` when that folder is not beside this one; it also adds a Part 2 list to `index.html`); screenshots `node shots.mjs <web/> 1`.

| Page | What it shows |
|---|---|
| `10-manage-options` | Four ways to manage another box (Manage right, embed, switch, forward), compared on one UI, a compromised home page, effort, fit with N heads. |
| `11-manage-pairing` | On the other box, Add a device chooses Watch or Watch and run its nights; the switcher lists scopes with their right (a three-box scope is one row). |
| `12-one-targets` | Targets for C11 (on dome-nuc) from garden-pi's page: both nights as lanes, ranked from the selected scope's box, *Add to C11's night*; Equipment and Logs greyed, open on dome-nuc. |
| `13-one-night` | C11's night read and saved on dome-nuc; on a laptop both nights side by side. |
| `14-one-monitor` | Monitor side by side: two panes, each with its own run line and Stop motion; the run bar follows the outlined pane. Red theme shot. |
| `15-model` | The model as a board: the three set-ups (two scopes, two cameras on one box, three heads on three boxes), the words, the rights. |
| `16-three-heads` | Three OTAs on one mount: the rig with box letters, a block with a row per head (LRGB split over heads), Monitor with three pictures and lanes (a head focusing while the others go on: superseded, see below), head C lost. Red theme shots. |

**Approved, with decisions that the pictures of page `16` (and the block of page `15`) predate:** a multi-head mount runs in lockstep. A block has one exposure length and one frame count for all heads, each head its own filter (and gain); no head sits out or focuses alone; autofocus stops and runs on all heads together. The design note says it; the pictures are not redrawn.
