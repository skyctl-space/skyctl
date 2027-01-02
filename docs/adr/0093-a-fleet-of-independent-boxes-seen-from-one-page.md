# 0093. A fleet of independent boxes, seen from one page

- Status: Accepted. Always available since 2026-12-31 and labelled **Beta** in the interface (the `SKYCTL_FLEET` flag is gone, see the addendum of 2026-12-31); two simulator servers only so far, being tried with two real computers; not run in Safari or over Tailscale
- Date: 2026-12-23
- Refines: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (pairing and tokens), [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) (the page's policy), [0057](0057-the-box-never-depends-on-a-connected-client.md)
- Design: [deep-sky/multiscope](../project/deep-sky/multiscope/README.md)

## Context

Some people run several telescopes, each with a box of its own, and want to see them on one screen. The owner decided (2026-12-23) to build this
now, to ship it after the first deep-sky release, and that typing the second box's 6-digit code on the first box's page is what lets that page in.

## Decision

1. **The page aggregates, no box does.** The page is served by one box (the *home box*) and talks directly to each other box with a key for that
   box, kept in the browser. No box holds another's password or key, and none is a point of failure for the others.
2. **The flag (removed 2026-12-31: see the last addendum).** Without `SKYCTL_FLEET=1` the fleet routes answer 404, no header differs, no preflight is answered that was not before, and a key
   bound to an origin gives its origin nothing.
3. **Pairing.** `POST /api/auth/pair` answers the preflight of a page on another box, and on the right code gives a **token, never a cookie**,
   bound to that page's `Origin`. The origin is not written into any list: a live token made for it is what allows it, so revoking the token
   (Settings > Security), leaving it unused for 30 days (each use starts the 30 days again, saved at most hourly), changing or removing the
   password, or resetting the box ends it. Pairing again from the same page replaces the key. `GET /api/hello` says `fleet: true`, so that a
   page can tell a box whose switch is off from a key that ended.
4. **What an origin must look like** before it may ask to pair: a private, loopback, link-local or tailnet IPv4 address, a single-label name, or a
   name under `.local`, `.lan`, `.home.arpa`, `.internal`, `.skyctl.link` (https only), or `.ts.net` of **this box's own tailnet**. A
   single label of two letters is refused: it can be a country's top-level domain. A public web site cannot
   even try a code. An origin an admin listed in Security is also accepted.
5. **The home box's list.** An admin adds another box (`POST /api/fleet/peers`, tag `security`): its address, and once paired its id and
   name, **never a key**. The page's `connect-src` names each address, never a wildcard, and only in answers to a signed-in caller (or on an
   open box). Because the list is on the box, another browser, or Safari after it cleared old data, still shows the cards and only asks to
   pair again. `img-src` is not widened: pictures of another box are fetched with the key and shown from a `blob:` URL. The policy belongs to
   a document, so a new peer needs a reload.
6. **The key only watches** (owner's decision, 2026-12-23). A token bound to an origin carries a **grant**, a name stored with it; the server
   keeps a route allowlist per name, judges such a token by it and not by its role, and refuses a name it does not know. The only grant is
   `watch`: `GET /api/hello`, `GET /api/glance`, `GET /snapshot.jpg` and `DELETE /api/fleet/key`, with or without an `Origin` and also while
   the flag is off; its page's preflight is answered for `GET` and `DELETE` of those only. It is not the page's good behaviour that keeps it
   from moving a mount or reading the site. Managing another box from one page is wanted later: that is a new grant name with its own list,
   and no stored key changes. It is not built.
7. **Nothing moves from the all-scopes view.** *Open* goes to that box's own page, where its own sign-in and confirmations apply, and a
   confirmation there names the box. The address carries the home page's origin (`&home=`), used only to draw a link back.
8. **Reading.** `GET /api/glance` is one small object, polled; it has no field for the site, a serial number, a path or an address (its alerts
   carry the box's own notice texts, which `/api/status` shows the same key). A status socket at a glance
   rate (proposed in the design) is not built: polling every few seconds is enough for cards, and it keeps `ws:` out of the policy.

## Threat model

What is protected: the other box's controls (the mount moves), its password, and the privacy of the site.

| Threat | What stands against it | What remains |
|---|---|---|
| A public web page, opened on the LAN, guesses pairing codes | the origin rule (4); the code lives 5 minutes, is burned after 5 wrong tries, and guesses are rate limited per address | a device or page *on the local network* can try, as it could already without a browser; it can burn a waiting code |
| Another page uses the pairing route to sign a browser in | only a token is given cross-origin, never a cookie; a request carrying the box's cookie from another origin is refused; `Access-Control-Allow-Credentials` is never sent | none known |
| CSRF with the victim's cookie or cached Basic | unchanged: only the box's own origin may use them | none known |
| A stolen key used from another web page | a bound token with another page's `Origin` is refused | a script that sends no `Origin` can use a stolen key, like any token |
| Script injected into the home page (XSS), or a later device served at the same origin, uses the keys | the server limits each key to watching (6); the page's policy (no inline or foreign script), no HTML sinks, safe text for neighbours' names (ADR 0070) | it can watch every paired box (state, run, last picture) and end its own keys |
| The relay's zone is taken over and an internet page gets a local name | `.skyctl.link` is accepted over https only; the relay publishes private addresses only (ADR 0085) | an attacker who controls the zone could try codes, which live 5 minutes |
| Somebody sniffs the LAN | nothing new: plain HTTP (ADR 0064) | the key can be read off an untrusted network, like the session cookie; use the Secure address or Tailscale there |
| The wrong box answers at an address (a new DHCP lease) | the client checks `box_id` in `/api/hello` before it sends a key | an honest-mistake guard only; a hostile box can claim any id (pinning stays open) |
| DNS rebinding against a box | unchanged Host check | none known |
| A stranger reads the home page to learn the other boxes | the policy names peers only for a signed-in caller | any signed-in device sees them |

Tokens are never put in a URL or a log; the audit log records the origin a key was made for.

## Not decided here

The joined scope (two boxes, one mount), driving from the fleet, the Observer role, pinning a box's identity, and finding boxes other than by avahi.

## Getting two boxes onto one network

A router or cable that both join, or, in the field, the second box joins the first box's hotspot (Settings > Wi-Fi offers it with the flag on;
it is the ordinary "join a network" change, so it goes back by itself unless Keep is pressed). A box's own hotspot has no routing (ADR 0081),
so a tablet on one box's hotspot cannot otherwise reach the other. Not tried on real boxes.

## Addendum (2026-12-23): one model for several scopes and several heads

Design: [deep-sky/multiscope/one-ui-and-heads-design.md](../project/deep-sky/multiscope/one-ui-and-heads-design.md). The vocabulary every later change uses:

| Word | What it is |
|---|---|
| **Box** | one SkyCtl server (`box_id`) |
| **Head** | one imaging camera with its own train; `<box_id>/main` today. It never moves a mount |
| **Scope** | one mount and everything on it (`scope_id`, made by its master at first start and kept in its settings) |
| **Master** | the box the mount is plugged into: mount, guider, night, dithers, flips, park |
| **Night** | a plan and its run; belongs to a scope, stored and run by the master |

Three rules: the page reads from every box but controls a scope only through its master; a box grants rights only for itself; nothing moves by hand from another box's page.

**Rights on a key.** A token bound to an origin stores its `rights`; each route says in `api-routes.json` which right reaches it (`remote`). Only `watch` exists. `manage` (nights of that box, ticked by its admin at pairing) and `link` (master to head) are later names with their own lines, and no stored key changes.

**In the API now:** `hello` says `fleet` and `scope: {id, name, role}`; the glance has `scope`, `heads[]` and `events: {epoch, seq}`; the home box's list is `{origin, box_id, name, scope_id}`; the page lists scopes, not boxes. With the flag off none of it shows (the `scope_id` is still made).

**Owner's decisions, not built:** the Manage right is chosen at pairing; a Start from another box's page needs nothing more on the box itself (it is recorded and shown there, and the key is revocable); the heads of a scope run in **lockstep** (a block has one exposure length and one frame count for all heads, each head its own filter and gain; no head sits out or focuses alone; autofocus stops and runs on all heads together).

## Addendum (2026-12-23): the Manage right is built

Owner's decisions of the same day: a second telescope is managed from one screen with a **Manage** right that the other box's admin ticks when making the pairing code (model M1 of the design); a Start from the other page needs nothing more on the box itself.

* `manage` = `watch` plus the box's nights, route by route (`"remote": "manage"` in `api-routes.json`, and the same list written again in `fleet_tests.rs`, so that adding a route is a visible security decision). No route that moves by hand, sets, secures, updates or deletes files has it. A stored `watch` key does not change.
* The right is chosen with the code (`page_rights`), never by the page that claims it. A code made with it cannot sign in anything but another box's page.
* The preflight is answered per method and route. The socket ticket of such a key is for `/api/ws` only, and it gets an allowlisted status without events.
* The site, paths and serial numbers are removed from every JSON answer to a bound key. **The site is not a secret from a Manage key**: altitudes and rise times over a night give it away. What is promised is that it is not handed over.
* A Start or Resume is limited to one in 30 s per key, audited, journalled and shown on the box's run bar.

| Threat | What stands against it | What remains |
|---|---|---|
| The home page is compromised and holds a Manage key | the route list; revocation on the box; 30 s between Starts; every act written down and shown there | it can plan, start, pause, skip, end and edit that box's nights: the mount then moves to catalogue targets inside that box's own guards (ADR 0070). It can unpark as part of a Start. It can learn the site roughly |
| Somebody reads the key off plain HTTP | as for any key (ADR 0064) | the same, from a script; use the Secure address or Tailscale on a network you do not trust |

Not run with two real boxes, in Safari or over Tailscale.

## Addendum (2026-12-24): what the review of the Manage right changed

A review on two simulator servers found that the route list held but that some content and behaviour did not. The choices below are **safe defaults taken before the owner decided**; each can be changed.

| Choice | The default | The other way |
|---|---|---|
| A bound key and *switch off at the end* | it cannot set or change `end.power_off` (create and import: off; save: the stored value), and a run that such a key started or resumed, or cut short with Skip or End, leaves the box on (journalled, also after a restart). A run the box's own page started and no other page touched is unchanged. The Start sheet says so | let a Manage key switch the box off, perhaps as a right of its own chosen with the code |
| A narrow window on a managed box | it stays on that box and asks: stay, or show this box. The phone header names the box | a read-only glance, or going home with a notice |
| `SKYCTL_FLEET` off (removed 2026-12-31: there is no flag, see the last addendum) | every bound key (watch and manage) is refused with 401, **suspended, not revoked**. This replaces decision 6's "also while the flag is off" | revoke them when a box starts with the flag off |
| What the status says to a key | no minutes to the meridian, no hour angle under any name, no flip countdown text, and the time zone as an offset only | round them (30 min, 5 degrees) instead of dropping them |
| Abort from the other page | `POST /api/night/plan/stop` is added to Manage: the page's Abort button was refused, and it only stops | hide Abort on a managed page |

The site is still not a secret from a Manage key (altitudes over a night give it away). A plan deleted with a Manage key is still gone, pictures loaded by `<img>` are still asked of the home box, and only Start and Resume are rate limited: none of these is changed here.

When the box stops taking the page's key, the page says so and greys Start and Stop motion. It finds out from `GET /api/hello` (open to any page) after a refused call, since a refused key gets no answer the page can read.

## Addendum (2026-12-31): the owner's decisions on what was open

Plan: [fleet-plan-2026-12-31.md](../project/fleet-plan-2026-12-31.md). Not built yet unless said.

* **Pinning a box's identity** (the open row of the threat model): before a page sends a key, it sends a fresh random challenge and the box answers an HMAC of it keyed with the key's stored hash; the page sends the key only when its own HMAC matches. A box that took over an address then learns nothing. ([#1365](https://github.com/skyctl-space/skyctl/issues/1365))
* **The Observer role is built now** (it was "not decided here"): a person who signs in and can only watch, a third role of ADR 0065 with the same redaction as a page key (no site, serial numbers, paths or meridian figures). Its own addendum, before the code, says what it reaches and how it relates to the `watch` grant. ([#1367](https://github.com/skyctl-space/skyctl/issues/1367))
* **Switch off at the end:** the default of 2026-12-24 is kept. A night a bound key started, resumed, skipped or ended leaves the box on; there is no right to switch it off.
* **Meridian figures:** kept dropped for a bound key (no minutes to the meridian, no hour angle, no flip countdown); they would give away the longitude.
* **A plan deleted with a Manage key** stays gone, as built.
* **A custom object** added to another box's night is copied along: a new route with `"remote": "manage"` creates it on that box, its texts through `clean_text` like any import, then adds it to the plan. ([#1368](https://github.com/skyctl-space/skyctl/issues/1368))


## Addendum (2026-12-31): no flag, labelled Beta

**The owner's decision, in chat:** the fleet is no longer gated by `SKYCTL_FLEET`. It is always available and the interface calls it **Beta** ("works on the simulators, being tried on real computers"). He wants to try it with two real computers, a Raspberry Pi and an ASIAIR Plus CM4 running SkyCtl OS.

**What was removed** (and nothing else):

* the variable `SKYCTL_FLEET` and the code that read it (`fleet::flag`, `Options::fleet`), and the `Access` switch (`set_fleet`, `fleet()`): every place that asked "is the fleet on?" now takes the answer yes;
* the 404 stand-in for the fleet routes (`FLEET_ROUTES`): `/api/fleet/peers`, `/api/fleet/key`, `/api/glance` and `/api/boxes/nearby` are real routes on every box;
* the suspension of bound keys while the flag is off (decision 2 and the row of the 2026-12-24 addendum), with the answer `error.fleet.off` and its tests: a key bound to a page is judged by its rights only, as it was with the flag on. There is no state in which a key stays valid when it should not: expiry (30 days unused), revoking, a password change and a reset end a key as before;
* `GET /api/hello` and `GET /api/status` say `fleet: true` always (older pages still read it; `hello` also always carries `scope`).

**What did not change:** the origin rules for pairing (4), the code (5 minutes, burned after 5 wrong tries, rate limited), tokens and never cookies, the route allowlists per right (`watch`, `manage`), the policy that names each peer only for a signed-in caller, no site, serial or path in the answers to a bound key, the 30 days unused expiry, the power-off rules of Manage keys and the pairing needing a password on the box that is paired with. Each is covered by a test in `crates/server/src/fleet_tests.rs`, which now runs on a box with nothing set.

**Threat model, replacing the row about the flag:**

| Threat | What stands against it | What remains |
|---|---|---|
| Every box now has the fleet routes and answers a page of another box's preflight (no flag to leave off) | the rules above, unchanged; the preflight is answered only for a page that holds a live key of this box or that is asking to pair with a valid origin; a box with no password refuses to make a code; `GET /api/hello` shows the box id, name and role to anyone who can reach it (as it did with the flag on) | a box on the local network answers its name and scope to a stranger on that network; there is no longer a switch that makes a box silent: an owner who does not want it has no password-protected way to turn it off |

**In the interface:** a **Beta** badge (the shared `Badge`) is on All scopes, the rig switcher (once another computer is added), Add a scope (the button and its sheet), the phone's Scopes tab, the Settings fieldset that makes a code for another computer's page, and Settings > Wi-Fi's offer to join the other computer's hotspot. A glossary term explains it. A box with no other computer added looks as it did: no switcher in the rig name, no Scopes tab, no Beta label. Its way in is Settings > Box, **Several telescopes**, **Add a scope** (with the Beta label), which opens All scopes; the switcher and the Scopes tab come with the first other computer. The test `a box with no other computer shows no fleet in its screens` keeps it so.

## Addendum (2026-12-31, later): the box proves it holds the key before the page sends it, and the page at another address says where the scopes are

Issues [#1365](https://github.com/skyctl-space/skyctl/issues/1365) and [#1364](https://github.com/skyctl-space/skyctl/issues/1364), the owner's decisions 1 and 2 of [the plan](../project/fleet-plan-2026-12-31.md). This closes the "pinning" row of the threat model. Everything above stays: the origin rules, the rights, the redaction, the 30 days, the rate limits. Nothing is widened.

**The challenge.** Before the page sends a key to another computer it asks `GET /api/fleet/proof?kid=<16 hex>&n=<challenge>`, with no key and no cookie.

* `n` is a fresh random 128-bit challenge made by the page (`crypto.getRandomValues`, hex).
* `kid` names the key without giving it away: the first 16 hex digits of SHA-256 of `<stored hash>|kid`. The stored hash is what the box keeps of every key (SHA-256 of it, ADR 0064), and the page can compute it from its key.
* The computer finds the live key bound to a page whose `kid` is that and answers `{proof}`: HMAC-SHA-256, as hex, keyed with the stored hash (its hex text) over `skyctl-fleet-proof-v1\n<box_id>\n<the origin the key was made for>\n<n>`. It keeps no state.
* The page computes the same from its key, the box id it paired with and its own origin, and **sends the key only when the two are equal**. SHA-256 and HMAC are in the page's code, because `crypto.subtle` does not exist on a plain `http` page, which is what a computer on the local network serves. A known answer is fixed in both languages (`the_fleet_proof_is_fixed_by_a_known_answer`, and the end-to-end tests).
* The route is open like `hello` (CORS `*`, no key), and a key bound to a page is refused on it. An unknown `kid`, a key that ended, a script's token and a malformed query give the same 404, so it is not a way to ask which keys exist. Somebody who does not hold the hash gets nothing from it: the proof is an HMAC, and the hash is never sent.

**How replay is prevented.** The computer has no state to replay against: it answers whatever challenge it is given, and the challenge is the page's, new each time (never reused, never derived from the time). An answer recorded earlier is for another `n`, so it does not match the one the page now holds. The origin and the box id are inside the HMAC, so an answer for another page, or another box that was paired with the same key, does not match either. The page trusts a proof for ten seconds and asks again after that and after any failed call, so a computer that takes the address over during a night is found within ten seconds, not at the next reload.

**What it does not do.** A computer that sits between the page and the real box and passes the challenge on gets a real answer: it can then also read the key off plain HTTP, as before (the Secure address and Tailscale are the answer to a hostile network). Somebody who has read `auth.json` of the real box holds the hashes and can answer, but they own that box. The code typed at pairing goes to a box that cannot yet be proved (it holds no key yet); that is what the 6 digits, their five minutes and the origin rules are for. The shortage left is the ten seconds, and the key travels in the clear on plain HTTP as before.

**An older box without the route.** The page **refuses to send** (the safe side, not a fall back to the old `box_id` check): the card says *Older version* and *{name} runs an older SkyCtl: update it*; a managed page says the same and sends nothing. A box that answers with a wrong proof is *Another computer answers at this address. Nothing was sent to it.* A box that is the computer but does not hold the key any more (it was revoked there) is *The key for this computer has ended*. So a box on beta8 or earlier stops being watched or managed from a page of a newer version until it is updated, and the other way round the older page keeps working with a newer box (it never asks).

**The page at another address of its computer (#1364).** A key lives in the browser per page address (`name.local`, `name.local:8080` and `10.42.0.1` are three), and is bound to that address on the other computer. The home computer now keeps, beside each entry of its list, `added_from`: the `Origin` of the page of its own that last added or paired the entry (checked as the address of a computer, never a key). A page of the same computer at another address, with no key for an entry whose `added_from` is not its own address, shows *Your scopes are at {address}* with a link to `{address}/#fleet`, and leaves out the cards that would only say *Pair this browser*. It is a link, never a redirect, and it changes nothing about how the computer answers. The address is checked by the page before it is a link (`http` or `https`, a host and a port, nothing else).

| Threat | What stands against it | What remains |
|---|---|---|
| A computer took over the address (a new lease, a hostile device) and claims the box id | the box proves it holds the key before it is sent one; a refusal sends nothing | it can learn the 6 digits of a pairing typed at that address, as before; a man in the middle that forwards the challenge |
| A recorded answer is played back | the challenge is the page's and fresh; the origin and the box id are in the HMAC | none known |
| The new route is used to find which keys exist | the same 404 for an unknown, an ended and a malformed query; the answer is useless without the hash | the route is open to any page on the network, like `hello` |
| The link to the other address points somewhere hostile | the address is the `Origin` the home computer saw from its own admin's page, checked as a computer's address, then checked again by the page | a computer's own address list is as trusted as its admin |

## Addendum (2026-12-31, later): every write a Manage key makes is limited per key

Issue [#1346](https://github.com/skyctl-space/skyctl/issues/1346). Only Start and Resume were limited (the addendum of 2026-12-24 said so). Now each key of another computer's page also has a **write allowance**: a burst of 10, refilled one a second (`REMOTE_WRITE_BURST`, `REMOTE_WRITE_PER_S`). It covers creating, saving, deleting and activating a plan, importing one, adding a target, a live edit and its undo, and keeping or putting back a frame. An eleventh write in a burst is refused with 429 `error.fleet.writes_too_fast`, which says in seconds when to try again (`Retry-After`, and `{seconds}` in the text) and is readable by the page. Every write that goes through is audited (`remote.write`) and journalled (`remote_write`) like a Start. Pause, Wait, Skip, End, Stop motion and Abort are **never** held back: stopping things must always work. The box's own page and every other caller are not limited by it. Which routes are limited and which are not (with why) is written down twice, in `limited_write` and `UNLIMITED_MANAGE`, and a test walks every Manage route, so a new write cannot be added without choosing. Nothing is widened.

| Threat | What stands against it | What remains |
|---|---|---|
| A compromised home page fills the disk with plans or rewrites a running night in a loop | ten writes, then one a second per key; each audited and journalled; the key can be revoked | about 3,600 small plans an hour from one key until somebody revokes it; each plan is as big as the box already allows |



## Addendum (2026-12-31, later): the nearby list without avahi's tools

`GET /api/boxes/nearby` asks `avahi-browse` first. Where it is not installed (`avahi-utils` is only recommended) the server browses `_skyctl._tcp` itself (`crates/server/src/mdnsbrowse.rs`): one multicast DNS question from an ephemeral port, the answers read for 2.5 s, no group joined, nothing announced. It lists nothing on a tailnet (owner's decision). What it hears is somebody else's text and goes through the same path as the avahi output (`clean_text`, `peer_origin`, this computer's id left out, at most 32), and a packet is read with every length, compression jump and count bounded. One interface (the system's choice for multicast) is asked; a computer on another network of a multi-homed one is typed by address. The route's answer gains `source` (`avahi` or `mdns`). Tested against a responder on a local socket; not yet run on a real network.

## Addendum (2026-12-31, later): the horizon and a custom object, two more routes for a Manage key

Two routes join the Manage right (both in `api-routes.json` with `"remote": "manage"`, the route walk in `fleet_tests.rs` lists them):

* **`GET /api/horizon`** (issue 1354). The computer's custom horizon, altitudes by azimuth with the names of what stands there. It carries no latitude or longitude, so it tells a page no more than the sky routes already do (a night's altitudes roughly give away the latitude, and that stays so); the page draws the hours a target spends behind the trees, as on the computer's own page. The page does not know where the computer is, so a stretch of horizon there is called *the horizon*, not by the name of what stands in that direction (the name is found from the azimuth, which needs the place).
* **`POST /api/sky/user-objects/copy`** (issue 1368, the owner's decision of 2026-12-31: copy custom objects along). *Add to {name}'s night* with an object of your own first makes that object on the other computer, then adds it to the plan. The route takes the body of `POST /api/sky/user-objects` with no `If-Match`, cleans the name and note with `clean_text` like any import (`origin` is `import`), keeps the limits of an object made there (name, coordinates, kind, the number of objects, a burst of ten writes then one a second per key), is written down in that computer's journal (`remote_write`, `object_copy`) and is idempotent: the same id at the same place is the same object, so adding it twice makes one; the same id at another place is a different object and gets a new id there. It does not list, change or delete the other computer's own objects (`GET`, `PUT` and `DELETE` on `/api/sky/user-objects` stay out of the right). A compromised page of yours could fill the other computer's object list up to its cap of objects, slowly; the objects are text and a position, and the person deletes them on that computer.
