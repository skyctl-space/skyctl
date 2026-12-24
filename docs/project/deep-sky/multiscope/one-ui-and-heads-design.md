# Several telescopes: one model for "manage two scopes from one page" and "N heads on one mount" (2026-12-23)

**Approved by the owner, 2026-12-23. Built: slice M0 only** (the model in the fleet's API and stored formats, watch-only). The owner's decisions are in section 8; where the text proposes something else, they win.

**Status of the pictures:** pages 15 and 16 were drawn before the lockstep decision. The owner (2026-12-23) gave the two use cases:

1. **Manage two independent telescopes and their plans from one UI, and monitor both.** This comes first.
2. **A multi-head mount**: several OTAs on one mount, each with its own SkyCtl box, only one box driving the mount and the plan (for example three equal OTAs, each with its own filter).

and asked that the second be designed **at once**, so that building the first does not have to be undone later. This note gives one model for both (section 1), checks what is built or open against it and names what must change **before** it merges (section 2), designs use case 1 on it (sections 3 to 5), extends the joined design from 2 boxes to N (section 6), and slices the work (section 7). Pictures: pages `10` to `16` of this folder (`index.html`), written by `gen-manage.py`. Earlier decisions stand: `joined-two-boxes-design.md` (its Decisions section), ADR 0093, and the owner's answers of today on the fleet review (the fleet key is watch-only on the server; the home box keeps the list of added telescopes; Wi-Fi settings let a second box join the first box's hotspot).

Checked against: `origin/main` (plan model `plandoc.rs`, mosaic `mosaic.rs`, routes `api-routes.json`, `web/src/api.ts`), `origin/fleet/server` (#1126) and `origin/fleet/web` (#1128), `.local/reviews/fleet-review-2026-12-23/`.

## 1. The shared model

### 1.1 Five words

| Word | What it is | Identity | Where it lives |
|---|---|---|---|
| **Box** | one SkyCtl server (a Pi or a mini PC) | `box_id` (`b_...`, built) | itself |
| **Head** | one imaging camera with its own train (wheel, focuser, rotator, cooler). A head never moves a mount. | `head_id = <box_id>/<camera role>`; the role is `main` today, `main2` for a second camera on the same box (J1) | the box it is plugged into |
| **Scope** | one mount and everything on it: 1 to N heads, one guider, one night at a time | `scope_id` (`s_...`), made once by its master and kept in its settings; a name (the rig name) | its **master** |
| **Master** | the box the mount is plugged into. It owns the mount, the guider, the night, dithers, flips, centring, park and the clock agreement. Fixed when heads are joined, never elected. | a role of a box in a scope | - |
| **Night** (a plan and its run) | belongs to a scope; stored and run by the master | `plan_id`, run id (built) | the master |

A standalone box is **a scope of one head whose master is itself**. It gets its `scope_id` the first time it starts with this version, so nothing has to be migrated when it later gains a second camera (J1) or a head on another box (J2).

The page also has the **fleet**: the list of scopes it shows, built from the home box's list of added boxes (decided today) and the keys this browser holds.

### 1.2 Three rules

1. **The page reads from every box; it controls a scope only through that scope's master.** A head box is never sent a control call by a page: the master sends it grants over the link (section 6).
2. **A box grants rights only for itself.** A key from box B says what B allows; no box hands out rights on another.
3. **Nothing moves by hand from another box's page.** Manual moves, Go to a coordinate, park and unpark by hand, autofocus by hand, the cooler, the focuser, settings, security, Wi-Fi, updates and deleting files stay on the box's own page with its own sign-in. A key may at most start, pause, skip or end a **night**, which moves the mount only as the box's own server decides (ADR 0070: ids resolved by the server, the Sun guard, the limits).

### 1.3 Rights on a key

| Right | Given by | What it reaches | Used by |
|---|---|---|---|
| `watch` | the box, at pairing (default) | its glance, each head's last picture, the thumbnails and the list of a run's frames | All scopes; the pictures of other heads in a joined scope |
| `manage` | the box, at pairing, only when its admin ticks it | `watch`, plus its own scope's night: plans, the sky search and visibility **as seen from that box**, Start, Pause, Resume, Skip, End, live edits, Stop motion, a status stream with nothing private | the one-page Targets, Frame, Night, Monitor, Review (use case 1) |
| `link` | the head box, at joining (J2.1) | the link socket only | master to head, server to server |
| (signed in) | the box's own page | everything, as today | "Open on dome-nuc" |

The right is **written on the token** (`TokenRec.rights`), and each route says which right reaches it in `api-routes.json` (`"remote": "watch"` or `"manage"`; absent: no key bound to a page origin reaches it). The access layer checks the pair on every call **whether or not an `Origin` is sent**. This is S1's fix in a form that a second and third right extend by adding lines, not code.

### 1.4 The model in the API

| Piece | Shape | Status |
|---|---|---|
| `GET /api/hello` | adds `fleet: true` (review W1) and `scope: {id, name, role: "standalone" or "master" or "head", master?: {box_id, origin}}` | change in #1126 |
| `GET /api/glance` | `{box_id, name, scope, heads: [{id, role, camera, filter, temperature_c, capture: {state, done, total}, last_frame_unix}], run, guide, mount, drive, alerts, events: {epoch, seq}}`. A head box answers `scope.role: "head"`, `run: null`, `guide: null`, `mount: false`. | change in #1126 (today: one flat `camera`, `capture`, `last_frame_unix`, and a field called `head` that is the journal's sequence number) |
| Last picture | `GET /snapshot.jpg?head=main` (default `main`) | small, before J1 |
| A remote status stream | `GET /api/ws?view=remote` with a ticket: the status without the site, serial numbers, paths, addresses (the Observer redaction of F3) | M1 |
| Plan form | `Block.heads?: [{head, filter, gain, offset, bin}]`; absent means the master's `main` with the block's own filter (every plan saved today). The block's exposure length **and frame count** are shared by all its heads. `Form.heads?: [{head, letter}]` names the scope's heads (A, B, C) when it has more than one. | documented now, built in J1 (schema 1 keeps unknown fields: an older build keeps them) |
| Progress and frames | `GET /api/plans/{id}/progress` and `GET /api/run/{id}/frames` per (target, block, **head**) | J1 |
| Journal and files | events about a capture carry `head`; FITS `SCOPEID`, `BOXID`, `HEAD`, `SESSNID`, `PLANID`, `SYNCGRP`; `session.json` and `frames.jsonl` beside the frames | J2.4, may come earlier (single box too) |

### 1.5 The model in the UI

* **The selector is the approved rig-name switcher.** It lists **scopes**, never boxes: Twin Askar is one row with its three boxes under it. With a `manage` key, choosing a scope keeps you on this page and every planning and running screen now talks to that scope's master. With a `watch` key, the row says "watch only" and choosing it offers *Open on dome-nuc*.
* **Cards and lanes are per scope; inside a scope, per head.** All scopes has one card per scope. Monitor has one picture and one lane per head. A head box shows up only inside its scope.
* **Every action names its scope** (built rule: "Park C11"); in a joined scope a head is named by its letter and box ("Head C, garden-pi-3").

### 1.6 The three set-ups in the one model

| Set-up | Scopes | Heads | Boxes | Keys the page holds |
|---|---|---|---|---|
| Use case 1: C11 on dome-nuc, Askar V80 on garden-pi | 2 | 1 each | 2, each its own master | `manage` on the other box (or `watch` only) |
| J1: two cameras on one box | 1 | 2 (`main`, `main2`) | 1 | none |
| Use case 2: three equal OTAs on one mount | 1 | 3 (A on the master, B, C) | 3 | `watch` on B and C for their pictures; control only through A |

## 2. What is built or open, checked against the model

**Change before they merge (cheap now, a migration later):**

| Where | Today | Change | Why now |
|---|---|---|---|
| #1126 `fleet.rs`, glance | flat `camera`, `capture`, `last_frame_unix`; `head` = journal sequence | `scope`, `heads[]`, `events: {epoch, seq}` | Every page and every box version in a mixed fleet must read it; changing it after release means reading both shapes for good. And "head" will mean a camera. |
| #1126 `access` store and layer | an origin-bound token is a Device token; S1's fix planned as a list of four routes in `layer` | `TokenRec.rights` (`watch` default), `remote` per route in `api-routes.json`, one check in `layer` | Manage and link become lines in the file; an OpenAPI test can then list what a key reaches. |
| #1126 hello | no fleet flag, no scope | `fleet`, `scope` | W1, and the page can fold a head box into its scope before it pairs. |
| #1126 home box's list (owner's decision of today, W3) | origins only | `{origin, box_id, name, scope_id}` (never a key) | the list is what draws cards per scope in another browser. |
| #1128 `fleet/store.ts`, `client.ts` | `Peer {box_id, name, origin, token}`, a card per box | `Peer` gets `rights` and `scope_id`; the store groups boxes into scopes; Switcher and cards list scopes | otherwise a joined scope shows as three cards and the store's saved shape changes. |
| #1128 `client.ts` | a fleet-only client beside `api.ts` | keep, but name it `BoxClient` and give it the shape the main screens will use (`api`, picture, ticket, status) | M2 makes every deep-sky screen use it; one client, not two. |
| ADR 0093 | item 6 "a Device key"; item 7 "nothing moves from the all-scopes view"; "not decided: joined scope" | an addendum: the five words, the three rules, the rights | the vocabulary every later pull request uses |

**Fine as it is:**

* **Plan model (`plandoc.rs`)**: schema 1 keeps unknown fields at every level, and `Block` already carries filter, count, gain, offset and bin. Per-head rows are an optional addition (1.4); no change before J1. The **Night editor** that is about to be built (approved sequencer page, not built yet) should key its rows by (block, head) with one head, so that J1 adds rows instead of reshaping the editor.
* **Mosaic (`mosaic.rs`, ADR 0092)**: a panel is a pointing of the whole scope, so all heads share it. Its field comes from the active optics, which is the master's `main` head: that is the right default (`framing.head` absent). With heads of different fields, the plan check warns ("head C's field is 20 % smaller: its panels will leave gaps"). No change now.
* **Run engine and `night.rs`**: untouched by use case 1. A remote Start is the same `POST /api/run` with the same checks (`runcheck.rs`).
* **`/api/status`**: unchanged for the box's own page; a key gets the `view=remote` stream instead, never the full one.

**If a shortcut is taken now, this is the rework later:**

1. A per-box glance and cards: reshape the API, keep the old shape forever for mixed versions, re-key the saved fleet in every browser and on every home box.
2. A hard-coded route list for the fleet key: a second list for manage, a third for link, and no test that walks them.
3. A manage feature built by copying screens into a "remote" version (or an iframe): two Night editors, two Monitors; every new feature twice.
4. A Night editor with one row per block: reshaped when the second head arrives.
5. No `scope_id` on a standalone box: J1 and J2 have to invent one and move saved plans, progress and goals under it.

## 3. Use case 1: four ways to manage another box from one page

| | **M1. A Manage right (recommended)** | M2. Embed the other box's page | M3. Switch to the other box's page (built) | M4. The home box forwards |
|---|---|---|---|---|
| How | B's admin ticks "may run its nights" when making the pairing code; the page's screens call B directly with that key | the home page shows B's own page in a frame, side by side or by the selector | *Open* goes to B's page; add a way back and the same switcher there | A's server keeps B's key and forwards `/peer/<id>/api/...` |
| One UI | yes: one Targets list for both nights, the nights on one axis, Monitor side by side | two apps in one tab; nothing across scopes (no one Targets list for both) | one scope at a time, a page load per switch | yes, as M1 |
| **A compromised home page** (XSS, or another device that gets A's address) | can read B's plans and run B's nights: start, pause, skip, end, edit. The mount then moves only to catalogue targets within B's guards. It cannot move B by hand, read B's site, change settings or security, or delete files. | cannot script B's frame (same-origin policy); can overlay B's frame to trick a tap (B allows framing only by origins it has paired) | nothing new | as M1, and a compromised **box** A also holds B's key on its disk |
| What else breaks | - | B's sign-in inside a frame: its cookie is not sent cross-site on plain HTTP (SameSite=None needs HTTPS) and Safari blocks it anyway, so the framed page needs a key in Safari's partitioned storage (unverified, and the 7-day cap applies); two copies of the app on an iPad over HTTP, where Safari's JavaScript is about 20 times slower (measured 2026-12-21) | Safari re-runs the app at each switch (slow on HTTP) | A is in the path of every call to B (against ADR 0093 rule 1); WebSockets forwarded |
| Fits the N-head case | yes: a joined scope's page reads its heads with the same client | no: a master's Monitor still has to read the heads' pictures itself | no | partly |
| Effort | server M, web M + M (one box-aware client for the deep-sky screens; mechanical) | server S-M (frame-ancestors per paired origin, key sign-in), web M (embedded shell), plus a real-iPad check first | S (review W4) | server L, web S |

**Recommendation: M1, with M3 kept for everything M1 does not cover.** It is the only option that gives one Targets list and one time axis for two nights. Its client is the one the joined scope needs anyway (a master's Monitor reads three heads' pictures). Its risk is bounded on the server: it only works when B's admin ticks Manage, it can only touch nights, and it is revocable on B. Equipment, Logs, Settings and files of B open on B's page (*Open on dome-nuc*, M3, with review W4's way back).

### Where M1 limits what a compromised home page can do

* **Granted on B, by B's admin**, at the code: "What may that page do? Watch / Watch and run its nights". The home page cannot raise its own right. Pairing again is needed to change it.
* **Server-side list** (1.3): every route without `"remote": "manage"` answers 403 to the key. A generated test walks `api-routes.json`, calls every route with a watch key and with a manage key, and fails if anything outside the list answers.
* **A remote Start is recorded and shown on B**: a journal event with the origin and the key's label; B's run bar says "Started from garden-pi's page"; B's notice shows the same. At most one Start or Resume every 30 s per key.
* **Sliding 30-day expiry** (review S2) and the badge "Key ended" (W6).
* **The site stays private**: the status stream is `view=remote`; `GET /api/sky/setup` answers without latitude and longitude to a key. Known leak, stated in the ADR: altitudes and rise times over a night roughly give away the latitude.

### The manage list (first draft, from `api-routes.json` on main)

* `watch`: `GET /api/hello`, `GET /api/glance`, `GET /snapshot.jpg`, `GET /api/run/:id/frames`, `GET /api/run/:id/frames/:n/thumb.jpg`, `DELETE /api/fleet/key`.
* `manage` adds plans: `GET/POST /api/plans`, `GET/PUT/DELETE /api/plans/:id`, `PUT /api/plans/active`, `POST /api/plans/:id/targets`, `GET /api/plans/:id/check|progress|export`, `POST /api/plans/import`;
  sky, as seen from that box: `GET /api/sky/objects`, `/objects/:id`, `/visibility`, `/tonight`, `/night`, `/month`, `/framing`, `/sky/*`, `GET /api/sky/lists`, `/lists/:uuid`;
  the run: `POST /api/run`, `/run/:id/resume|pause|wait|skip|end|edit|undo|frames/keep`, `POST /api/mount/stop` (Stop motion), `POST /api/auth/ws-ticket` and `GET /api/ws?view=remote`, `GET /api/events`.
* Never to a key: everything else, among it `/api/status`, the `moves` routes outside the run (Go to, recentre by hand, autofocus by hand, park), focuser, cooler, settings, security, Wi-Fi, box, files, update.

## 4. Use case 1 on screen (pages 11 to 14)

* **Pairing (11)**: on B, Settings > Security > Add a device asks "For another box's page: Watch, or Watch and run its nights" and lists both. On A, the card of the new scope says *Manage* or *Watch*.
* **The selector (12 to 14)**: the rig name is the switcher (approved). On a manage scope the top bar carries a chip "on dome-nuc" and the rail stays: Targets, Frame, Night, Monitor, Review talk to dome-nuc. **Equipment and Logs are greyed with their reason** ("on dome-nuc's own page") and a button *Open on dome-nuc* (ADR 0021: greyed with its reason, never hidden).
* **Targets (12)**: "Your nights" shows **both scopes' nights** as lanes (C11's and Askar V80's, each with its free time), then the candidates ranked **for the selected scope's site** (from its box). The object card's button names the scope: *Add to C11's night*; *Add to Askar V80's night* is in its menu.
* **Night (13)**: the document of the selected scope's plan, read and saved on its master. The run bar names the scope ("Start C11's night"). On a laptop, **both nights side by side**.
* **Monitor (14)**: *One* or *Side by side*. Side by side: one pane per scope with its picture, chips and its own run line with Pause, Skip, More and Stop motion; Stop motion acts on its own pane's scope and says so.
* **Phone**: unchanged from page 09: the Scopes tab and a Glance per scope. Nights are edited on an iPad or a laptop (decided 2026-12-22).

## 5. What the owner does on a night with two scopes (the workflow)

1. Afternoon, on the iPad: open garden-pi, Targets. "Your nights" shows the C11 night is empty and the Askar's has 1 h 15 free. Pick for each, *Add to C11's night* / *Add to Askar V80's night*. Frame each in Frame (the selector switches). Check both in Night.
2. Dusk: Night, *Start C11's night*; switch, *Start Askar V80's night*. (No "start all": each Start names its scope and runs its own checks.)
3. Night: Monitor side by side; All scopes when away; alerts from both on the phone.
4. Something on C11's rig (a cable, a cooler) needs Equipment: *Open on dome-nuc*, and back with the way back chip.

## 6. Use case 2: from 2 boxes to N heads (3 tested on paper)

Everything in `joined-two-boxes-design.md` holds; what changes with N:

* **Groups.** One start of all live heads is a **group** (`SYNCGRP`). The master gives each live head an exposure grant (`expose.go`, with its own deadline) and moves nothing until **every** grant is closed (its `expose.done` or its deadline plus the clock uncertainty). Silence of any head delays a move by at most one exposure plus 2 s.
* **Lockstep (decided): all heads do the same steps together** (expose, autofocus, dither, flip, centre). A block has one exposure length and one frame count for all heads; each head has its own filter (and gain, offset, bin). No head sits out. Example, three equal OTAs on the Rosette: block 300 s x 60: A Ha, B OIII, C SII.
* **Dither, flip, centring, park**: once for the scope, between groups, inside a quiet window drawn across every head's lane. After a flip each head gets `flip.done` (pier side and turn for its headers).
* **Autofocus (decided): all heads stop.** When autofocus is due (by any head's trigger: every N frames, temperature), every head stops exposing and all of them focus together, each with its own focuser and stars. The next group starts when the last one has finished. No head focuses alone while others expose.
* **Guiding**: one guider on the master, unchanged. Guide RMS over each frame goes back to the head that took it.
* **Drop of any head**: as decided for B: its lease runs out, it finishes and keeps its open exposure, takes nothing new; the scope goes on with the others, and "Wait for C" is offered; it joins at the next group when back. **Drop of the master**: every head finishes its exposure and takes nothing (no free-run, decided). Two heads down is the same rule twice.
* **Clock**: each head's offset against the master, measured on its own link; the master may set a head's clock when the head is not synchronised (decided).
* **Files**: each head's frames on its own box. Review shows a group as one column with one thumbnail per head (N rows); *Where the files are* has one download per box; the night's list (JSON) joins them on `(session_id, barrier_id)`.
* **The page**: the master's Monitor shows N pictures (3: three columns; 4 and more: a grid with the selected head large) and the Together lanes (one per head, guiding, mount). It reads each head's picture **from that head's box** with a watch key (rule 1). The rig drawing marks every device with its box letter; A, the master, in ember.
* **Mosaic**: one pointing for all heads; the panel grid from the master's head; a smaller head is warned about (2).

Cost of N against 2: the link, grants and barrier code are written for a set from the start (J2.2, J2.5, J2.6), which costs about the same as for one peer; the multi-process simulator runs three heads; J2.8's assertion runs with three. The UI adds the grid of pictures and N rows per block. Estimate: J2 grows from 5 to 6 weeks to 6 to 7.

## 7. Slices

S under a day of agent work and a short review, M a few days, L a week or more. Use case 1 first (owner's order), on the model, so nothing in it is redone for use case 2.

| # | Pull request | Size | Needs |
|---|---|---|---|
| **M0** | **Model fixes in #1126 and #1128 before they merge**: glance `scope`, `heads[]`, `events.seq`; hello `fleet` and `scope`; `scope_id` made at start; `TokenRec.rights` and `remote` in `api-routes.json` with the layer check (S1, as decided: watch only); the home box's list with `box_id`, `name`, `scope_id` (W3, as decided); web store grouped by scope, Switcher by scope; ADR 0093 addendum (the words, the rules, the rights) | M | in the fleet branches now |
| M1 | Server: the `manage` right (pairing grant chooses it on B; the manage lines; `view=remote` status stream; remote Start journal, notice and rate; `sky/setup` without the site to a key); the generated test that walks every route with both rights | M | M0 |
| M2a | Web: `BoxClient` (`api`, `useStatus`, tickets, pictures) as a context, home and peers alike; the run bar and Monitor use it | M | M0 |
| M2b | Web: Night, Targets, Frame and Review use it (mechanical) | M | M2a; after the Targets/Frame/Night and sequencer pull requests (same files) |
| M3 | Web: the selector keeps you on the page for a manage scope; Equipment and Logs greyed with *Open on dome-nuc*; scope-named Start and confirmations; "Started from garden-pi's page" on B; the way back (W4) | S-M | M1, M2a |
| M4 | Web: Monitor side by side; "Your nights" lanes for every managed scope in Targets; Night side by side on a laptop | M | M3 |
| M5 | Tests: three simulator boxes (`scripts/sim/fleet.sh`), Playwright manage flows on phone and desktop; a manage key refused everywhere else | S-M | M1 to M4 |
| J1 | Two cameras on one box: `main2`, `Block.heads`, progress per head, Night rows per head, Monitor two pictures and lanes | L | owner exception for `engine*` |
| J2.0 to J2.8 | As in `joined-two-boxes-design.md`, written for N heads from the start: grants and barrier over the set of live heads, autofocus on all heads together, drop of any head, three-head simulator and assertions | L x 3 | hardware for the night test |

Use case 1 (M0 to M5) is about 3 weeks of agent work; M0 is the only piece with a deadline (before #1126 and #1128 merge). J1 about 2 weeks; J2 about 6 to 7 weeks.

## 8. The owner's decisions (2026-12-23)

1. **Manage another box with M1**, a *Manage* right **chosen at pairing** by that box's admin ("Watch and run its nights" when making the code). Its plans then show in Targets, Night and Monitor of the first box's page; equipment, settings and manual moves stay on its own page. Accepted: a compromised first page could run the other box's nights.
2. **A remote Start needs nothing more on the other box.** It is recorded and shown there, and the key is revocable.
3. **A multi-head block is one exposure length with a row per head**, and (lockstep) one frame count for all heads.
4. **Multi-head autofocus: all heads stop.** More generally the heads run in lockstep: no head sits out or does a step alone.
5. Use case 1 (two independent scopes, one page) comes first; the multi-head case is designed for now so that nothing is redone.

Also for now (the earlier decision on the fleet review): a key bound to a page is **watch-only**, and `watch` reaches `GET /api/hello`, `GET /api/glance`, `GET /snapshot.jpg` and `DELETE /api/fleet/key` only. The run's frame list and thumbnails, which section 3 also lists under `watch`, are not marked yet: a line each in `api-routes.json` when a page needs them.

Not checked: any of this on real boxes, in Safari, or over Tailscale; the manage list against routes added after `origin/main` of today; Safari's partitioned storage in a frame (M2).
