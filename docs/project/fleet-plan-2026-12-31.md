# The fleet: what is built, what is open, and the order of work (2026-12-31)

The fleet is several SkyCtl computers seen and run from one page ([ADR 0093](../adr/0093-a-fleet-of-independent-boxes-seen-from-one-page.md) and its addenda; design in [deep-sky/multiscope](deep-sky/multiscope/README.md) and [one-ui-and-heads-design.md](deep-sky/multiscope/one-ui-and-heads-design.md)). The owner decided on 2026-12-31 that it is **always on and labelled Beta**: the `SKYCTL_FLEET` switch is being removed in a pull request of its own, and this plan assumes it is gone.

Every item is written as what the software will do (the owner's rule: track the solution and its reason, not the quirk of one device). Each is marked:

- **Build now**: the simulators are enough.
- **Real test first**: it needs the two-box test ([fleet-two-box-test.md](fleet-two-box-test.md)) or another real device.
- **Owner**: a decision, asked as a question with the recommended answer first.

## 1. What is built

All of it on main, tested on two or three simulator servers only (`scripts/sim/fleet.sh`, `web/e2e/fleet.spec.ts`, `crates/server/src/fleet_tests.rs`).

| Pull request | What it gave |
|---|---|
| [#1126](https://github.com/skyctl-space/skyctl/pull/1126) | Server: `GET /api/glance`; pairing from another computer's page gives a token bound to that page's origin (never a cookie); the origin rule (private addresses, `.local` and the like, own tailnet only); the home box's list of peers feeding `connect-src`; `GET /api/boxes/nearby` through `avahi-browse`; the model words (box, head, scope, master, night) in `hello` and the glance |
| [#1128](https://github.com/skyctl-space/skyctl/pull/1128) | Web: All scopes cards, Add a scope, the switcher in the rig name, the phone's Scopes tab, the per-box client and store |
| [#1136](https://github.com/skyctl-space/skyctl/pull/1136) | Server: the Manage right, chosen on the other computer when its code is made; `"remote": "manage"` per route; a status stream with nothing private; Start and Resume once in 30 s per key, audited, shown on that computer's run bar |
| [#1152](https://github.com/skyctl-space/skyctl/pull/1152) | Web: Targets, Frame, Night, Monitor and Review of another computer from this page; Equipment and Logs greyed with *Open* |
| [#1154](https://github.com/skyctl-space/skyctl/pull/1154) | Web: every scope's night together (lanes in Targets, Night side by side, Monitor side by side, Tonight every scope) |
| [#1157](https://github.com/skyctl-space/skyctl/pull/1157) | Fixes from the Manage review: a key never switches a computer off; the narrow window asks; ended keys greyed; Abort in Manage |
| [#1339](https://github.com/skyctl-space/skyctl/pull/1339) | Retry steps 1, 2, 5, 15, 30, 60 s, *Stop retrying*, *Keep trying* (#480) |

Pictures of what was built beside the mockups: [built-fleet-2026-12-23](deep-sky/built-fleet-2026-12-23/README.md), [built-fleet-manage-2026-12-23](deep-sky/built-fleet-manage-2026-12-23/README.md), [built-fleet-views-2026-12-24](deep-sky/built-fleet-views-2026-12-24/README.md). User guide: [deep-sky.md, Several telescopes](../guide/deep-sky.md#several-telescopes).

Two things to know for a test: **All scopes is on the Deep sky screen**, so the computer that serves the page must be in Deep sky mode (still offered only with `SKYCTL_DEEPSKY=1`); and the keys live in the browser **per page address** (`http://name.local`, `http://name.local:8080` and `http://10.42.0.1` are three different pages).

## 2. What is untested

Nothing of the fleet has run on two real computers, in Safari (iPhone or iPad), in Chrome with its Local Network Access checks, over Tailscale, with one computer on the other's hotspot, or with `avahi-browse` on SkyCtl OS. The two hardware-checklist rows (*Several boxes*, *Fleet Manage*) are unticked. Tonight's test (Pi and ASIAIR Plus CM4 on SkyCtl OS) covers most of this: [fleet-two-box-test.md](fleet-two-box-test.md).

## 3. Open items

Issues: F1 [#1344](https://github.com/skyctl-space/skyctl/issues/1344), F2 [#1345](https://github.com/skyctl-space/skyctl/issues/1345), F3 [#1346](https://github.com/skyctl-space/skyctl/issues/1346), F4 [#1355](https://github.com/skyctl-space/skyctl/issues/1355), F5 [#1347](https://github.com/skyctl-space/skyctl/issues/1347), F6 [#1348](https://github.com/skyctl-space/skyctl/issues/1348), F7 [#1349](https://github.com/skyctl-space/skyctl/issues/1349), F8 [#1350](https://github.com/skyctl-space/skyctl/issues/1350), F9 [#1351](https://github.com/skyctl-space/skyctl/issues/1351), F10 [#1352](https://github.com/skyctl-space/skyctl/issues/1352), F11 [#1353](https://github.com/skyctl-space/skyctl/issues/1353), F12 [#1354](https://github.com/skyctl-space/skyctl/issues/1354); H1 to H6 [#1356](https://github.com/skyctl-space/skyctl/issues/1356) to [#1361](https://github.com/skyctl-space/skyctl/issues/1361). The answered questions' issues are in 3.4.

### 3.1 Found in the code

| # | What the software will do | Why | Mark |
|---|---|---|---|
| F1 | A managed computer's frame thumbnails (Monitor filmstrip, Logs story) are fetched from **that** computer with its key and shown from a `blob:` URL, like the card pictures. | `Filmstrip.tsx` and `Story.tsx` use a relative URL, so on a managed scope they ask the home box for a run it does not have (the ADR's addendum of 2026-12-24 says pictures by `<img>` still go to the home box). One computer's data is never shown as another's. | Build now |
| F2 | A card for a computer whose `hello` has no `fleet` says *runs an older SkyCtl: update it*, not *Switched off*; the code that suspended keys while the switch was off goes. | With the fleet always on, the only computer without it is an older version; "switch it on" would send the person looking for a setting that no longer exists. | Build now (after the switch-removal pull request) |
| F3 | Every write a Manage key can make (plan create, save, delete, add target, live edit) is rate limited per key, as Start and Resume already are. | A compromised home page could otherwise fill the other computer's disk with plans or edit in a loop. Only Start and Resume are limited today. | Build now |
| F4 | SkyCtl OS lists the computers nearby in *Add a scope*: the image carries `avahi-utils`, or the list says why it is empty. | `GET /api/boxes/nearby` needs `avahi-browse`, a *Recommends* of the package; whether the SkyCtl OS image installs it is unchecked. | Real test first |

### 3.2 Differences from the approved mockups

The mockups were approved; where the build is simply short of them, the item is to build it. Where the build differs on purpose, the owner decides (3.4).

| # | What the software will do | Why | Mark |
|---|---|---|---|
| F5 | All scopes cards as drawn (02, 03): tonight's strip on a time axis with flip and hold marks and *now*; alerts with their time and a link to the journal; the round trip of the last glance (*LAN 4 ms*). | The owner likes timelines: two flips at once or a silent box show as shapes; a slow link explains a stale card. | Build now |
| F6 | A solar or parked computer is one line on All scopes and on Monitor's strip (*recording*, *parked*). | It has no night to draw; a full card for it pushes the deep-sky scopes off an iPad. | Build now |
| F7 | The switcher (04) draws each scope's small rig drawing and has *Add a scope*. | The rig drawing is how scopes are told apart elsewhere; adding is now only on All scopes. | Build now |
| F8 | Targets for another scope (12): the heading names the scope, a line says *ranked from {box}'s site and field*, each lane's free time is counted over **its own** computer's dark hours, and the iPad *Add* row does not wrap. | The fleet may span sites; counting over this page's dark hours gives the wrong free time there. | Built 2026-12-31 ([built-fleet-2026-12-31](deep-sky/built-fleet-2026-12-31/README.md)) |
| F9 | Night side by side (13): the read-only pane has hour labels, progress bars and Moon waits, and the saved revision is shown. | The other pane is read to compare: without the hours and progress it cannot be compared. | Built 2026-12-31 ([built-fleet-2026-12-31](deep-sky/built-fleet-2026-12-31/README.md)) |
| F10 | Monitor (14): the strip marks flips, warnings and filter changes; each managed pane has *More* with End and Abort. | Mockup 14; End and Abort are already in the Manage right, only their place is missing. | Built 2026-12-31 ([built-fleet-2026-12-31](deep-sky/built-fleet-2026-12-31/README.md)) |
| F11 | On a managed scope the status bar shows that computer's alerts from its glance, each named (*on {box}: drive 92 % full*). | Today it only says the page works on another computer, so a cooler or drive alert there is missed. | Built 2026-12-31 ([built-fleet-2026-12-31](deep-sky/built-fleet-2026-12-31/README.md)) |
| F12 | A managed computer's map and object pane draw its horizon: it sends the horizon profile (altitude by azimuth), never latitude or longitude. | Whether a target clears the trees is what planning needs; a horizon profile does not locate the site. | Build now |

### 3.3 Real computers, browsers and networks

| # | What the software will do | Why | Mark |
|---|---|---|---|
| H1 | Two real computers on one network: pair, watch, *Open* and back, a snapshot, Manage a night, revoke. | The whole fleet has run on simulators on one machine only. | Real test first |
| H2 | Safari on iPhone and iPad reaches the other computer (fetch and the status socket), keeps its keys, and when Safari has cleared them the card offers *Pair this browser* (built). | Safari may delete a site's script storage after 7 days without a visit and may treat a private address differently; its JavaScript is 20 times slower on plain HTTP (measured 2026-12-21). | Real test first |
| H3 | Over Tailscale the page at the home box's `https://…ts.net` name adds the others by their `https` tailnet names, and *Add a scope* says so for a plain `http` address. | An `https` page cannot call `http` (mixed content); pairing from a `.ts.net` page is accepted only from the computer's own tailnet. | Real test first |
| H4 | One computer joins the other's hotspot (Settings, Wi-Fi, *Join another computer's hotspot*), is reached by its `.local` name over it, and falls back to its rescue hotspot when the first is gone. | The field case; a computer's hotspot has no routing (ADR 0081). | Real test first |
| H5 | The retry steps on a real restart and a pulled cable: *Trying again in…*, *Stopped trying*, *Reconnect*, *Keep trying*. | Built today (#1339) on simulators. | Real test first |
| H6 | Chrome on a laptop reaches the other computer from the home page with no Local Network Access prompt (both are private addresses), or the page says what to allow. | Chrome now asks before a page reaches the local network from a public one; private to private should pass, unverified. | Real test first |

### 3.4 Decided by the owner (2026-12-31)

The twelve questions were answered the same day; see section 5. Six become work (Q1 to Q5, Q10), six keep what is built (Q6 to Q9, Q11, Q12) and get no issue.

| # | What the software will do | Why | Issue |
|---|---|---|---|
| Q1 | A page opened at another address of its computer (`:8080`, the IP, `10.42.0.1`) says *Your scopes are at {address}* with a link; the home box remembers the address its peers were added from. | Keys belong to one page origin; a link is clearer than pairing again, and the computer keeps answering on every address. | [#1364](https://github.com/skyctl-space/skyctl/issues/1364) |
| Q2 | Before sending a key, the page has the computer answer an HMAC of a fresh challenge keyed with the key's stored hash; no match, nothing is sent. | A computer that took over the address would otherwise get a key it can use from a script with no `Origin`. | [#1365](https://github.com/skyctl-space/skyctl/issues/1365) |
| Q3 | Where `avahi-browse` is missing, a built-in mDNS listener finds nearby computers. No tailnet listing. | *Add a scope* is empty without `avahi-utils`. | [#1366](https://github.com/skyctl-space/skyctl/issues/1366) |
| Q4 | An Observer role: a person who signs in and can only watch, with the same redaction as a page key; an ADR addendum first. | Built now by the owner's choice, consistent with ADR 0065's roles and the `watch` grant. | [#1367](https://github.com/skyctl-space/skyctl/issues/1367) |
| Q5 | The joined scope starts with J2.0 to J2.3 (the ADR, link pairing, the link socket, simulators with a shaper), on simulators, after the two-box test. | The design is approved and written for N heads; these slices need no rig. | [#1369](https://github.com/skyctl-space/skyctl/issues/1369), [#1370](https://github.com/skyctl-space/skyctl/issues/1370), [#1371](https://github.com/skyctl-space/skyctl/issues/1371), [#1372](https://github.com/skyctl-space/skyctl/issues/1372) |
| Q10 | A custom object added to another computer's night is copied along by a new Manage route, cleaned with `clean_text` like any import. | Today it is refused, so a target of your own cannot go to the other telescope. | [#1368](https://github.com/skyctl-space/skyctl/issues/1368) |
| Q6 | Kept: a night another page started, resumed, skipped or ended leaves the computer on. | Nothing happens that nobody at that computer asked for. | none |
| Q7 | Kept: a narrow window on a managed computer asks *Stay on {name}* or *Show {home}*. | The page never changes telescope by itself. | none |
| Q8 | Kept: no minutes to the meridian or hour angle to a Manage key. | They give away the longitude. | none |
| Q9 | Kept: a plan deleted with a Manage key is gone. | The owner's choice. | none |
| Q11 | Kept as built: the reload on switching, *Open* on the phone, no run bar under Scopes, the read-only other pane. | Each was a deliberate safety or simplicity choice. | none |
| Q12 | Kept: the fleet stays on the Deep sky screen; a solar test sets `SKYCTL_DEEPSKY=1`. | The fleet is for deep-sky nights. | none |

## 4. Order of work

One pull request per row, rows batched where they touch the same files (CI is congested). Rows 1 and 2 first.

| Order | Pull request | Items | Size | Waits for |
|---|---|---|---|---|
| 0 | Fleet always on, labelled Beta (in progress, another pull request) | - | S | - |
| 1 | The two-box test tonight; its debrief turns failures into issues | H1 to H6, F4 | - | row 0 deployed (no flag since 2026-12-31) |
| 2 | Pictures from the right computer; the older-version card | F1, F2 | S | row 0 |
| 3 | Manage writes rate limited per key | F3 | S | - |
| 4 | All scopes and the switcher as drawn; solar or parked as a line | F5, F6, F7 | M | - |
| 5 | Targets, Night and Monitor of another scope as drawn | F8, F9, F10 | M | - |
| 6 | The managed computer's alerts and horizon | F11, F12 | S-M | - |
| 7 | Fixes from tonight's debrief | from row 1 | S-M | row 1 |
| 8 | The key's proof before it is sent; the wrong-address link | Q2, Q1 | M | - |
| 9 | The built-in mDNS listener | Q3 | S-M | - |
| 10 | A custom object copied along | Q10 | S | - |
| 11 | Observer: ADR addendum, then the role and its route walk | Q4 | M | - |
| 12 | Joined scope J2.0 (ADR), then J2.1, J2.2, J2.3 | Q5 | L | row 1 |

## 5. Decisions of 2026-12-31

The owner's answers to the questions of this plan, the same day:

1. **Another address of the same computer:** the page says where your scopes are, with a link (not a redirect).
2. **Pinning:** the HMAC challenge before a key is sent.
3. **Discovery:** a built-in mDNS listener only, where `avahi-browse` is missing; no tailnet listing.
4. **Observer:** build it now, consistent with ADR 0065's roles and the `watch` grant, after an ADR addendum.
5. **Joined scope:** J2.0 to J2.3 on simulators after tonight's two-box test.
6. **Switch off at the end from another page:** keep; the computer stays on.
7. **Narrow window:** keep *Stay* or *Show home*.
8. **Meridian figures:** keep them dropped.
9. **A plan deleted with a Manage key:** keep; it is gone.
10. **A custom object:** copy it along through a new Manage route, cleaned with `clean_text`.
11. **The differences built on purpose:** keep all as built.
12. **Solar:** the fleet stays Deep sky only.

Decisions 2, 4, 6, 8, 9 and 10 are also recorded in [ADR 0093](../adr/0093-a-fleet-of-independent-boxes-seen-from-one-page.md) (addendum of 2026-12-31).
