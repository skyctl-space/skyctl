# The Plan: its store, the explicit target and start times

The design of the deep-sky **Plan**: an ASIAIR-like plan of several targets, each with its own exposures, filters and times, kept on the box, drawn on the shared sky map, and run by the sequencer. **Status: accepted (owner, 2026-12-20: all ten questions answered with their defaults).** **Nothing here is built.** It turns the owner's walk-through decisions of 2026-12-20 ([asiair-to-skyctl-walkthrough-2026-12-19.md](../asiair-to-skyctl-walkthrough-2026-12-19.md#decisions-owner-2026-12-20), items 2 to 6) into something exact to build. Guiding (item 7) is designed elsewhere and is not touched here.

It sits on top of what is already agreed and does not change it: the sequencer's one document ([sequencer.md](sequencer.md)), the run that survives a power cut ([persistent-run.md](persistent-run.md), [ADR 0080](../../adr/0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md)), unattended nights ([unattended-nights.md](unattended-nights.md)), the on-error policy ([error-handling.md](error-handling.md)), the sky map's view profiles ([sky-map.md](sky-map.md)) and the shell ([shell.md](shell.md)). Where this file seems to disagree with one of them, that file wins and this one is wrong: say so in review. Gaps that need the owner are in [Questions for the owner](#h-questions-for-the-owner).

## What the owner decided (2026-12-20)

From the walk-through, quoted here so this file can be read alone:

* **(2) The target is explicit.** The object card gets *Use as target* (or *Add to run*). Looking at another object never changes the run's target.
* **(3) An ASIAIR-like Plan from the start.** Observation lists grow into a Plan with exposures, filters and times per target. This needs the plan store, the target list and the path on the map.
* **(4) A run centres on its target at its start**, and a single *Solve* and *Sync* are offered before the Last solve panel exists.
* **(5) The Target form offers per-step gain and autofocus every N frames**, autofocus off by default. Autofocus every N frames has never run on a real focuser: the form says so.
* **(6) Target start times are in the first release**, not only end conditions, with the wait rules of unattended-nights.md.

## What exists today

Read from `main` at `ff47d6a2` (2026-12-20). Tested on simulators only.

* **The target is implicit.** `lastObjectOf()` in `web/src/deepsky/capture/store.ts` reads the first entry of the sky card's recent objects (`RECENTS` in `web/src/sky/skyCard.tsx`, the browser's own storage). The Target form's name, *Centre on* (`deepsky/capture/Centre.tsx`) and the flip's `object_id` (`useStart` in `store.ts`) all follow it. Looking at another object changes all three for the next Start.
* **The run's settings are a device setting**, not the box's: `capture-plan` (`RunPlan` in `store.ts`, through `useDeviceSetting`). Another iPad sees another plan.
* **The night runner** (`crates/server/src/night.rs`, `POST /api/night/plan`) runs one target: up to 12 steps of filter, frames, exposure and gain (`PlanStep`, `MAX_STEPS`), rounds or a loop for a time, ends at dawn, below an altitude or at a clock time (`must_end`, `end_at_unix`), the meridian flip by `object_id`, dither, autofocus every N frames (`nightnodes.rs`, `AutofocusTrigger`), camera reconnect, cover and light nodes. It "survives nothing": its state is in memory. Per-step `gain` exists in `PlanStep` and the page does not send it.
* **Centre on** (`crates/server/src/recentre.rs`, `POST /api/night/recentre`, tag `moves`): Go to by id, expose, solve, sync, Go to again, until within 2 arcminutes, at most 4 rounds. Accepts `dso:`, `star:` and `user:` ids, refuses bodies. It is a separate press, not part of a run.
* **Solve and sync** exist as routes (`POST /api/solve`, tag `session`; `POST /api/solve/sync`, tag `moves`); no deep-sky panel offers them alone.
* **Observation lists** (`crates/server/src/skystore.rs`, `/api/sky/lists*`, tag `settings`): references only (`Item { ref, note }`) and a `next` marker, kept at `<state>/sky/lists/<uuid>.json` with `write_private`, a `.bak`, a revision per list and `If-Match`; a damaged file is moved aside; a newer `version` is read-only. Import and export as CSV or JSON (`skyimport.rs`). A list never moves the mount ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md) R5).
* **Tonight and visibility** (`skytonight.rs`, `GET /api/sky/tonight`, `GET /api/sky/visibility`): the night from local mean solar noon, the dark window, rise, transit and set at an altitude limit, the Moon's distance, an altitude curve of 25 points. These run in the sky's own pool and, while a recording runs, answer from the cache only ([ADR 0072](../../adr/0072-the-sky-pack-and-the-sky-pool.md) item 6).
* **The Plan workspace** has the map (`ds.framing`, `web/src/deepsky/framing.tsx`) with the sheet's object card (`ObjectCard` in `skyCard.tsx`: visibility, the Framing block, *Add to list*, Go to that asks). `ds.target_card`, `ds.target_planner`, `ds.tonight`, `ds.saved_targets` and `ds.projects` are *Coming soon* ([panels.md](panels.md)). `SkyMapView` has no `list` prop yet (sky-map.md draws one for P1; it is not in `web/src/sky/SkyMapView.tsx`).

## (a) User stories

Each story names what the person does and what the box must do. Times are examples.

**1. Planning an evening at home.** In the afternoon, on a laptop at home over Tailscale (or an iPad on the sofa), the person opens **Plan**. The plan picker in the toolbar says *Tonight* (the active plan). They search "M42" in the field on the map, the map centres on it and the target card shows its altitude tonight, the Moon's distance and the framing. *Add to plan* puts it in as target 1 with the plan's default blocks (L 20 x 120 s). They add M78 and the Horsehead, drag M78 to the end, and give the Horsehead a start time of 23:30 because it clears a roof then. The **Dry run** tab says, in words, when each target will start and end and why, and warns that M78 gets only 40 minutes before dawn. Nothing moves; nothing needs the camera or the mount. The plan is saved on the box as they go (no Save button). The box must be on: the plan lives on the box.

**2. Planning at the rig.** At dusk, on the iPad at the telescope, the person opens Plan. The camera, the mount and the solver are connected. They tap M42 on the map; the card says it is the plan's target 1. They press **Go there now** (it asks, names the target and the distance) to look at the framing, then **Solve** once to check the pointing. In Sequence they check the Target form, switch *Centre at the start* on (it is on by default), and press **Start** in Run state: the Start sheet lists the moves the run will make ("Go to M42 and centre now; Go to the Horsehead at 23:30; Park at dawn"), the unattended choice (*Wait for me*, the default) and asks.

**3. Editing during a run.** At 22:10, while M42 runs, the person adds NGC 2024 between M42 and the Horsehead and lowers M42's L frames from 40 to 30. Both apply at once, with *Undo* (owner, 2026-12-17). M42's running frame is not touched. The dry run, worked out again, says NGC 2024 now gets 25 minutes before the Horsehead's 23:30 start. The stored plan gets the same changes (Q2).

**4. A restart.** At 23:20 the box loses power while it is waiting for the Horsehead's 23:30 start, tracking NGC 2024. Power is back at 23:24. The prologue runs ([persistent-run.md](persistent-run.md#b-the-recovery-prologue)): the run was in a wait for a start time, which needs no move, so it carries on waiting. At 23:30 the Horsehead needs a Go to. That is the first move after an interruption: with *Wait for me* the run waits for Resume and says so ("The Horsehead's start time came: the mount must move. Waiting for you."); with *Go back to the plan* it runs the recovery chain after its 3 minute grace ([unattended-nights.md](unattended-nights.md#the-chain-after-a-power-cut-at-2-am-checked-step-by-step)). The plan file and the run's copy are both on the box's disk and both survive.

**5. The next evening.** The person opens Plan and the same plan is there, as it was left at the end of the run (with the edits of story 3). The target card shows "Last run: 30 of 30 L" read only. Start takes the plan as it is (Q5).

## (b) The data model

### One document: the plan is the form of the sequence document

The sequencer has **one** document ([sequencer.md](sequencer.md#the-document-and-the-run)): the Target form generates the tree, and editing either edits the same versioned JSON. The Plan does not add a second format. **A plan is a sequence document**; the Plan workspace and the Target form edit its **form** part, and the server **generates** its **tree** from the form.

```
plans/<uuid>.json
  schema_version, kind "skyctl.sequence", id, rev, name, night, created_utc, changed_utc
  form       what the person edits: defaults, start, end, targets with blocks       (this file)
  tree       generated by the server from the form: start, targets, end, triggers  (sequencer.md)
  unattended, on_error, resolved_defaults                                           (unattended-nights.md, error-handling.md; at Start)
  ...        any field this box does not know, kept as it is
```

* **The client never sends a tree.** Every write sends the form; the server compiles the tree (`plancompile`, pure, below) and stores both. A test checks that compiling the stored form gives the stored tree.
* **When the tree editor is built** (`ds.sequence_tree`, later), a target node edited in the tree is marked `detached: true`. The compiler then keeps that node as it is, and the Target form shows that target read only with the words "Edited in the tree". This is the one way the two can differ, and it is said on screen.
* **`schema_version`** starts at 1. A newer version than the box knows is read only: never rewritten in the old shape, never started (as `skystore.rs` and persistent-run.md (f) do).
* **Unknown fields are kept** through a load and a save, at every level (a `#[serde(flatten)]` map of the rest, as the sequencer's S1 requires).

### The form

```json
{
  "defaults": {
    "blocks": [{ "filter": "L", "exposure_s": 120, "count": 20, "gain": null, "offset": null, "bin": 1 }],
    "constraints": { "min_alt_deg": 30, "moon_min_sep_deg": null },
    "centre_on_start": true,
    "autofocus": { "at_start": false, "every_frames": null },
    "dither": null,
    "format": "fits"
  },
  "start": { "when_sun_below_deg": -12, "cool": { "target_c": null } },
  "end": { "when_sun_above_deg": -12, "at_local": null, "then": "park", "cooler_off": true, "warm_min": null },
  "flip": { "after_min": 5, "recentre": true, "settle_s": 10 },
  "targets": [
    {
      "id": "tgt_01JFX3K5R7",
      "object": { "id": "dso:M 42", "name": "Orion Nebula", "ra_deg": 83.82, "dec_deg": -5.39 },
      "enabled": true,
      "note": "",
      "start": { "rule": "at_time", "at_local": "23:30" },
      "end": { "when_done": true, "at_next_start": true, "at_local": null, "below_alt_deg": null },
      "constraints": { "min_alt_deg": 30, "moon_min_sep_deg": 40 },
      "framing": { "angle_deg": 92.0, "mosaic": null },
      "centre_on_start": true,
      "autofocus": { "at_start": false, "every_frames": null },
      "dither": null,
      "order": "in_turn",
      "rounds": 1,
      "blocks": [
        { "id": "blk_01JFX3KA2M", "enabled": true, "filter": "Ha", "exposure_s": 300, "count": 24, "gain": 200, "offset": null, "bin": 1 }
      ]
    }
  ]
}
```

The coordinates are illustrative example values of a catalogue object, not a site.

| Field | Meaning | Default | Today's equivalent |
|---|---|---|---|
| `target.id`, `block.id` | stable ids made by the server (a prefix and a ULID), never reused, never changed by an edit | made at creation | none |
| `object.id` | **always an id**: `dso:`, `star:` or `user:`. A typed coordinate becomes a person's object first (`POST /api/sky/user-objects`, ADR 0070 R1 and R6), so every target has an id the flip and *Centre on* can use | | `object_id` (flip only) |
| `object.name`, `ra_deg`, `dec_deg` | a copy, for the screen and the run's frozen document; the server fills them from the catalogue or the store and never takes them from the request (R1, R7); the name goes through `clean_text` | | |
| `enabled` | off: the target stays in the list and its number, and is skipped (the run says so) | true | `PlanStep.disabled` |
| `start.rule` | `asap` (when the previous target ends), `at_time` (not before `at_local`), `when_up` (not before it rises above its `min_alt_deg`) | `asap` | none |
| `start.at_local` | `HH:MM`, the box's local time on the plan's night ([e](#e-start-times)) | | none |
| `end` | the target ends at the **first** of: all its blocks done (`when_done`), the next target's start time (`at_next_start`), a clock time (`at_local`), below an altitude (`below_alt_deg`); dawn and the plan's end always apply | `when_done` and `at_next_start` true | `must_end`, per plan |
| `constraints` | `min_alt_deg` (and the custom horizon when it exists), `moon_min_sep_deg`; later the Moon's illumination and *Moon down* | the plan's defaults | `end_when_below_deg` |
| `framing.angle_deg` | the sky angle wanted (ADR 0071's convention); used by the rotator, and by the manual rotation helper without one; `null` = as the camera is | null | none |
| `framing.mosaic` | a grid of panels ([ADR 0092](../../adr/0092-a-mosaic-is-one-target-with-panels.md)): one target node per panel (`tgt_...-pnl_...`) | null | none |
| `centre_on_start` | the target's acquire is `slew_center` (Go to, solve, sync, Go to again: `recentre.rs`) instead of a plain `slew` | **true** (owner item 4) | separate press |
| `autofocus.at_start`, `autofocus.every_frames` | autofocus on stars before the first frame, and after every N frames | **off** (owner item 5) | `AutofocusTrigger` |
| `dither` | `{every_frames, arcsec, settle_s}` | **off** | `DitherRequest` |
| `order`, `rounds` | `in_turn` (L R G B, L R G B: a cloud costs every filter a little) or `one_after_another` (all L, then all R); rounds of the whole set | `in_turn`, 1 | `rounds` |
| `block.gain`, `offset`, `bin` | per block; `null` = as the camera is | null, null, 1 | `PlanStep.gain` (not sent) |

Limits, checked by the server: 200 plans, 50 targets a plan, 12 blocks a target (`night::MAX_STEPS`), 100 rounds, an exposure up to 3600 s (`night::MAX_EXPOSURE_S`), 100,000 frames a block, a file of 2 MiB.

Plan-level fields:

* `night`: the evening the plan is for (`YYYY-MM-DD`), or `null` for **the next night that has not ended** ("Tonight"). Times are resolved against it ([e](#e-start-times)).
* `start.when_sun_below_deg`: nothing of a target starts before the Sun is below this (default -12). A run started in daylight waits; it never starts a target in daylight.
* `start.cool.target_c`: cool the camera at Start to this temperature (null: the cooler is left as it is). Cooling is `moves` in the API's words (it switches the cooler), and is part of what Start asks for.
* `end`: dawn, an optional clock time, then `park`, `home` or `none`, and the cooler off; the moving ones are listed at Start.
* `flip`: as the Target form has it today (`flip_after_min` 0 to 15, `flip_recentre`, `flip_settle_s`); it applies to every target, each with its own object id.

### How the form compiles into the tree

`plancompile` (pure: no clock, no device, no file; the night is an input) turns the form into the sequencer's tree ([sequencer.md](sequencer.md#the-document-and-the-run)):

| Form | Tree |
|---|---|
| `start` | Start area: `unpark` when the mount is parked by the box (moves nothing), `cool_camera` when set, `wait_until` Sun below the limit |
| each enabled target | a `target` container with `constraints`, then: `wait_until` its start rule; `acquire` (`slew_center` or `slew`, then `rotate` when an angle is set and a rotator is connected); `autofocus` when `at_start`; a `loop` of its blocks in `order` for `rounds`, each block a `switch_filter` and an `expose` of `count`; its `until` from `end` |
| target `dither`, `autofocus.every_frames` | the target's own triggers |
| `flip` | the global `meridian_flip` trigger |
| `end` | End area: `cooler_off` (or `warm_min`: a `warm_camera` node with `minutes`, run after the park, ADR 0099), `park` or `home`, `notify` |

**Stable ids.** A generated node's id is made from the ids it comes from: `tgt_X.wait`, `tgt_X.acquire`, `tgt_X.blk_Y.expose`. So an edit that does not remove a block keeps every id, and the run journal's lines (`frame_accepted` names its node) stay true across edits while running. A removed block's frames stay in the journal and on the drive; only the count left goes.

### Plans and observation lists

* **A list stays a plain list**: references and notes, no exposures, no times, never moves anything (R5). Lists keep their routes, their CSV and JSON formats and their import (the list formats of `crates/server/src/skyimport.rs` carry references and positions only).
* **A list becomes a plan by a copy**: *Make a plan from this list* (`POST /api/plans` with `from_list`). Each item that resolves becomes a target with the plan's default blocks and the item's note; an item that does not resolve is listed and left out, never guessed (as `skytonight.rs` marks `resolved: false`). The list is not linked: changing it later does not change the plan.
* **A plan's targets export as a list** (`GET /api/plans/{id}/export?format=csv|json&as=list`): the list formats, references only. A **whole plan** exports as its own JSON (`kind: "skyctl.sequence"`) and imports as a new plan (`POST /api/plans/import`, with a dry run, every text through `clean_text`, overrides dropped as `skystore.rs` does).
* **ASIAIR, NINA and other plan formats**: not in the first release. An import would be a new reader like `skyimport.rs`, one per format.

### Plans and the persistent run

* **At Start the run takes its own copy.** `POST /api/run` copies the plan's document into `runs/<run>/document.json` with `resolved_defaults` and the night resolved to UTC ([persistent-run.md](persistent-run.md#a-what-is-saved)). The run never reads the plan file again.
* **While a run of a plan is active, the run is the only writer of that plan.** An edit in Plan or Sequence goes through the run (`POST /api/run/{id}/edit`): it applies at once to the run's document, as an `edit` line of the run journal with its inverse for Undo (sequencer.md, decision 11), and the same change is written to the plan file (Q2). A direct `PUT` of that plan answers `409 plan.running` with the run's id. The running step is never changed.
* **After the run** the plan is a plan again. The run's folder keeps its document and journal (the Review reads them); the plan shows the last run's counts read only.
* **A restart** changes nothing in the plan files. The run is recovered from its own folder (persistent-run.md); the Plan workspace shows the plan as stored and the running one marked.

### Where it is stored

On the box's own disk, in the state folder next to the settings (`/var/lib/skyctl` in the package), **never on the capture drive**:

```
/var/lib/skyctl/plans/
  active                one line: the id of the active plan (absent: none)
  <uuid>.json           one plan (the document above)
  <uuid>.json.bak       the version before the last write
```

* Written as `skystore.rs` writes a list: `write_private` (a temp file, flushed, renamed, the folder flushed; mode 0600), the old file copied to `.bak` first. One lock for each read-modify-write. A file that cannot be read is looked for as `.bak`, then **moved aside** (`.damaged-<time>`), reported, never deleted. At most 10 writes a second for the box (`429`).
* A revision per plan; every write sends `If-Match` with the revision it read; stale is `409` with the current plan, as lists do.
* The plan store is held in memory; a GET never reads the disk.
* It is a store of the HTTP layer (like `skystore.rs`), never touched by the engine thread.

## (c) The routes

Conventions of [api.md](../../reference/api.md): every route in `crates/server/data/api-routes.json` with its tag; every tag but `security` is open to the `device` role ([ADR 0065](../../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md)); every `POST`, `PUT` and `DELETE` takes an `Idempotency-Key` ([ADR 0057](../../adr/0057-the-box-never-depends-on-a-connected-client.md)); `settings`, `moves` and `destructive` requests are audited ([ADR 0067](../../adr/0067-the-audit-log.md)). Errors and notices are keys from `messages.en.json` ([ADR 0053](../../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)).

| Method and path | Tag | Body and answer |
|---|---|---|
| `GET /api/plans` | `read` | `[{id, name, rev, night, targets, changed_utc, running_run_id?}]` and `active` |
| `POST /api/plans` | `settings` | `{name, night?, from_list?, from_plan?, id?}`; `201` with the plan. `from_list` copies a list's items, `from_plan` duplicates. A free `id` is kept (Undo of a delete) |
| `GET /api/plans/{id}` | `read` | the plan with its `ETag` |
| `PUT /api/plans/{id}` | `settings` | the whole form, `If-Match` required (`428` without, `409` stale with `current`); `409 plan.running` while a run of it is active; answers the plan with its new tree |
| `DELETE /api/plans/{id}` | `settings` | `If-Match`; answers the plan so Undo can post it back with its id; refused while it runs |
| `PUT /api/plans/active` | `settings` | `{id}`: the plan the Sequence workspace shows and starts |
| `POST /api/plans/{id}/targets` | `settings` | **Use as target and Add to plan**: `{object_id, mode: "add" \| "replace", target_id?, at?}`. `add` appends (or inserts at `at`) a target with the plan's default blocks; `replace` changes the object of `target_id` and keeps its blocks and times. The server resolves the id (R1); a body (`body:`) is refused in the first release (Q8). `If-Match`. While a run of the plan is active this is an edit of the run (below) |
| `GET /api/plans/{id}/check` | `read` | validation and the dry run on the plan's night: `{blocking: [...], warnings: [...], timeline: [...], totals}` ([e](#validation-messages), [dry run](#the-dry-run-output)); `?night=YYYY-MM-DD` to try another night. Sky maths: see Q6 |
| `GET /api/plans/{id}/export` | `read` | `?format=json` the plan; `?format=csv\|json&as=list` its targets as a list |
| `POST /api/plans/import` | `settings` | a plan's JSON as a new plan; `?dry_run=true` saves nothing |
| `POST /api/run` | `moves` | **Start**: `{plan_id, rev, confirm: true, unattended}`; validates (a blocking error refuses, there is no "start anyway"), copies, starts; `201 {run_id}`. It moves the mount (centre at the start), switches the cooler and parks at the end: `moves`, and it asks. See Q1 and ADR 0082 for ADR 0070 R5 |
| `POST /api/run/{id}/edit` | `session` | `{base_revision, ops: [...]}`: the same operations as the plan's form (set a field, add, remove, move a target or a block); answers `{revision, undo: {revision}}`; a change to the running node is refused with its reason |
| `POST /api/run/{id}/undo` | `session` | `{revision}`: puts back the document before that revision (only the newest edit not yet undone) |

The run's pause, resume, stop and journal routes are the sequencer's and persistent-run.md's (`GET /api/run/{id}/journal`); they are not repeated here.

Notes:

* **No route moves the mount from a list**, and no `moves` route names a list or the sky store (`no_route_that_moves_takes_a_list` in `crates/server/src/openapi.rs`). Start is `POST /api/run`, which names a plan in its body, not a list in its path. That is within R5 as amended by [ADR 0082](../../adr/0082-a-run-from-a-plan-moves-the-mount-on-its-own-record.md) (Q1).
* **Why `/api/run/{id}/edit` is `session`, not `settings`:** it changes what a running thing does next (api.md: `session` "starts, stops or interrupts something"). An edit that adds a target adds a future Go to; the person editing is there, and the Go to still goes through the server's checks when it comes.
* **Audit volume.** Every plan edit is a `settings` request and is audited (at most 30 a minute an actor). The page saves a field when it is committed (blur, Enter, a stepper released), never on each keystroke.
* **Single Solve and Sync** (owner item 4) use the existing `POST /api/solve` and `POST /api/solve/sync`; nothing new on the server.

## (d) The UI

Every rule of [shell.md](shell.md) holds: the page never scrolls, a panel draws only its body, greyed with a written reason, every drag has a number field and a menu twin, no native time picker (night use), every string is a key. Sizes per [sizes.md](sizes.md).

### The Plan workspace

```
iPad landscape 1180 x 820 (workspace 1108 wide right of the rail)
+-------------------------------------------------------------------------------+
| toolbar: [Plan: Orion night v] [Tonight v]                     [Dry run (2)] |
+-----------------------------------------------+-------------------------------+
|                                               | Plan (ds.plan_targets)        |
|     sky map (ds.framing, view plan)           |  1  M42       now    to 22:40 |
|     1 --- 2 --- 3   numbered targets, path    |  2  NGC 2024  22:40  to 23:30 |
|     Moon, meridian                            |  3  Horsehead 23:30  to 05:10 |
|                                               |  + Add from search            |
|                                               +-------------------------------+
|                                               | Target card (ds.target_card)  |
|                                               |  altitude curve tonight       |
|  [time bar: three days, now]                  |  [Add to plan] [Use as target]|
+-----------------------------------------------+-------------------------------+
  Tonight (ds.tonight) and Target planner (ds.target_planner) as strips under them
```

| Size class | Layout |
|---|---|
| iPad landscape 1180 x 820 | map main (at least 560 x 420); right column 384: **Plan** (open), **Target card** (open), Target planner and Tonight as strips, Projects and Saved targets as strips (sky-map.md's dock for Plan plus the new panel) |
| iPad portrait 820 x 1180 | map on top (at least 60 percent of the height), the column under it as tabs: Plan, Target card, Planner |
| Laptop 1440 x 900 | as landscape, column 372 to 520; Tonight open |
| Phone | More, Plan: the plan's targets as a read-only list with their times, and the map read only; one sentence: "Plans are edited on an iPad or a laptop" |

**Layout changed 2026-12-21 ([ADR 0084](../../adr/0084-one-map-component-owns-search-selection-plan-and-framing.md), designed, not built):** the sketch above and the table below show today's separate Plan and Target card panels in the right column. They become the Plan and Target tabs of the map panel's own rail ([map-component.md](map-component.md)); the column keeps Tonight, Target planner, Saved targets and Projects.

**The toolbar** (shell.md: Plan's toolbar has Tonight, Month, Projects; the *Search* item is removed, the search is on the map and `/` focuses it): the **plan picker** (the active plan's name; a menu with the other plans, *New plan*, *Duplicate*, *Make a plan from a list*, *Import*, *Export*, *Rename*, *Delete* with Undo), the **night** (*Tonight* or a date, our own date control), and a **Dry run** chip with the count of warnings (it opens the dry run in a float on a tablet, beside the map on a laptop). *Tonight* and *Month* are built (L8a): *Tonight* puts the plan's `night` back to `null`; *Month* is a calendar of the month (`GET /api/sky/month`: the Moon and the dark time of every evening and, for the plan's targets, the three best evenings of each by the target's own `min_alt_deg` and `moon_min_sep_deg`, the dry run's rules) and a tap on an evening writes it to the plan's `night` (an edit like any, refused while a run holds the plan; evenings that are over are not offered). *Projects* opens the Projects strip (`ds.projects`, [panels.md](panels.md)): a first slice with no store of its own, see its row.

**The map** (`ds.framing`, view `plan`, [sky-map.md](sky-map.md#view-profiles)): the plan's targets as **numbered** marks in plan order with the **path** between them (skyview's `observation_list` layer through the `list` prop P1 drew: `{ids, path, next}`); every target has an id, so there are no coordinate-only targets to leave out. A tap selects an object in Plan's selection; a tap on a plan target selects its row too. The time bar moves the map's time; a dragged time shows each target where it will be. The map never moves the mount.

### The Plan list (`ds.plan_targets`, new)

One row a target, in plan order: the number, the name, the start (a time, *at once* or *when it rises*), the end the dry run computed, and a short block line ("Ha 24 x 300 s, OIII 24 x 300 s"). A disabled target is struck through with *Off*. A row's menu: *Move up*, *Move down*, *Sort by start time*, *Turn off*, *Remove* (Undo). Dragging a row has those as twins. Selecting a row selects its target on the map and in the card. The running target is marked *Imaging* and its row cannot be removed, moved or retimed (the reason under it). *Add from search* focuses the search on the map (built in slice S1 of map-component.md).

Why a new panel and not `ds.target_planner`: the planner ranks what is worth observing tonight (the catalogue), the list is what this plan does. Two jobs, two panels (Q10).

### The target card (`ds.target_card`, since slice S2 of map-component.md the Target tab of the map panel's rail or sheet; the panel is retired)

Built from the sheet's `ObjectCard` content, in the right column:

* the name, kind, magnitude and size;
* **tonight's altitude curve** (`GET /api/sky/visibility`, its `curve`): the dark window shaded, the target's minimum altitude as a line, the plan's window for this target as a band, its start time as a mark, *now* as a mark;
* rise, transit and set at its limit; the Moon's distance and illumination at the target's best time; the Sun's distance;
* **framing**: the field with the object in it at the target's angle (the Framing block, `GET /api/sky/framing`), the angle as a number field with steppers (stored in the plan); *Frame this target* opens Frame with it selected (sky-map.md Q6);
* the note (editable when the object is in the plan);
* **actions**: when the object is not in the plan, **Add to plan** (primary, never moves, shell.md) and **Use as target**; when it is, "Target 2 of this plan", its start, end and blocks, *Edit in Sequence* and *Remove from plan* (Undo). **Go there now** stays (asks, names target and distance; greyed while a run or recording runs, sky-map.md).

### The Target form's changes (`ds.target_form`, Sequence)

* At its top, a **target chooser**: the active plan's targets as compact rows (number, name, start); the form below edits the selected one. Sequence's selection (`row`) and the map's tap select it (sky-map.md, selection). An empty plan shows "No target yet. Use *Use as target* or *Add to plan* on an object's card" and *Open Plan*.
* The target's name is the object's, not the last object looked at. The folder name follows the target's name (editable, cleaned).
* **Blocks** replace *Add a filter*: one row a block (filter, exposure, count, **gain**, on or off), *Add a block*. Gain is greyed with its reason when the camera has no gain control.
* **Start**: *At once* (after the previous target), *At a time* (a time field), *When it rises above* its minimum. **End**: *When the frames are done*, *At the next target's start* (on by default when the next one has a time), *At a time*, *Below an altitude*.
* **Centre at the start** (on by default). *Centre on* and a single **Solve** and **Sync to this solve** stay as presses below it, for now (owner item 4): Solve shows the result as a line (RA, Dec, angle, scale, distance from the mount's position); Sync asks first (it is `moves`: it changes where the mount believes it points).
* **Autofocus**: *At the start* and *Every N frames*, both off by default, with the line "Autofocus during a run has not been tried on a real focuser yet." Greyed with its reason without a focuser.
* **Dither** off by default (unchanged: refused off the `other` profile today, with the switch the form already offers).
* The plan's own settings (the night's start and end, the flip, the cooler, park at the end) move to a **Plan settings** section at the end of the form, shared by all targets.

### Where start times are shown until the night strip exists

The night strip (sky-map.md Q5) and `ds.tonight` come later. Until then:

* the Plan list's start and end columns (from the dry run);
* the target card's altitude curve with the target's band and start mark;
* the Dry run's timeline in words;
* Run state: "Next: the Horsehead at 23:30 (in 41 min)" while it waits.

### Greyed, with the reason (ADR 0021; shell rule 4)

| Control | Greyed when | Reason (key) |
|---|---|---|
| *Use as target*, *Add to plan* | the plan is a newer version than the box knows | `plan.why.newer_version` |
| | the object is the Sun, the Moon or a planet (Q8) | `plan.why.body_target` |
| | the plan has 50 targets | `plan.why.full` |
| *Use as target* on the running target | always | `plan.why.running_target` ("{target} is being imaged. Add the object instead, or skip the target first.") |
| Remove, move, change the start of the running target | always | `plan.why.running_target_fixed` |
| Start and end time fields | the target has started | `plan.why.started` |
| *Centre at the start* | no plate solver or no index files for the focal length | `plan.why.no_solver` |
| *Autofocus* | no focuser connected | `plan.why.no_focuser` |
| Block gain | the camera reports no gain control | `plan.why.no_gain` |
| *Go there now* | a recording or a run is on | as today (`sky.why_recording`) |
| *Solve*, *Sync to this solve* | a recording or a run exposes; no camera in Still mode | `plan.why.camera_busy` |
| The target card's visibility of an object not seen before | a recording runs (ADR 0072: new searches wait) | a chip: `sky.waits_for_recording`. The plan's own checks: Q6 |
| Every edit on a phone | always | `plan.why.phone_read_only` |

### Strings

Every text is a key ([ADR 0053](../../adr/0053-translate-the-interface-by-key-and-let-the-server-send-keys.md)); a sentence is one key with named parameters; a count uses `_one` and `_other`. The page's keys live under `plan.*` (`plan.use_as_target`, `plan.add_to_plan`, `plan.start.at_time`, `plan.list.ends_at`); the server's check messages under `plan.check.*` in `crates/server/data/messages.en.json`, with parameters, for example `plan.check.start_before_previous` "{target} starts at {time}, before {previous}, which comes before it ({previous_time}). Change the order or the time."

## (e) Start times

### What a start time means

* **A start time is "not before".** The target starts at the first moment after its time when its constraints hold (altitude, Moon, the night's start). A target whose start time comes while it is below its minimum waits for it to rise, until its own end; then it is skipped with the reason.
* **It ends the target before it**, by default: the previous target's `at_next_start` is on when the next target has a start time. The previous target finishes the frame it is exposing (the interrupt policy `finish_frame`, sequencer.md) and ends. A frame of 600 s may make the next start up to 10 minutes late; the dry run says so. Q7 offers a hard start.
* **Times are the box's local time** on the plan's night, as file names are (ADR 0031). The page shows the box's zone beside the time when the device's differs (shell.md, status bar). The run's frozen copy stores the resolved UTC time beside the local one; the run reads only the UTC one.
* **The night** is the one `skytonight.rs` uses: 24 hours from local mean solar noon. 01:30 belongs to the night that began the evening before. A local time that does not exist on that night (a clock change) moves to the first valid minute after it; a time that occurs twice takes the first. The check says so.

### What the box does while it waits for a start time

A wait for a start time is a **planned wait** of the plan (`wait_until`): not a person's pause, not a hold of an error ([unattended-nights.md](unattended-nights.md#holds-are-not-pauses)). Its deadline is the start time itself, so principle 2 of unattended-nights.md (no wait without a deadline) holds.

| | Before the first target | Between two targets |
|---|---|---|
| Mount | where it is; tracking as it is. Nothing is sent until the first target's acquire | stays on the previous target, tracking (no move) |
| The flip limit during the wait | not applicable | **tracking is switched off at the flip limit** (a stop, not a move: the rule of persistent-run.md decision 5, used here too); the next target's Go to puts the mount on the right side |
| Park during a long wait | no (Q3) | no by default; Q3 offers *Park during waits longer than {minutes}* |
| Cooler | cooling from Start to the plan's target (Q4) and kept there | kept at the target |
| Camera | idle (no frames) | idle |
| Run state | "Waiting for dark: the first target starts at 21:10" or "Waiting for M42's start at 22:00 (in 18 min)" | "Waiting for the Horsehead's start at 23:30. The mount tracks NGC 2024." |
| Pause | Pause and *Pause until* work as on any step | |

### After a restart, and other cases

| Case | What happens | Why |
|---|---|---|
| A restart **before** the start time | the prologue; the wait carries on by itself (a `wait_until` is evaluated again with the time now, persistent-run.md (b) 4) | nothing has to move |
| The start time comes **after** a restart | its acquire is the **first move after an interruption**: *Wait for me*: the run waits for Resume, with the message "{target}'s start time came: the mount must move. Waiting for you."; *Go back to the plan*: the recovery chain, after its grace, counted as one of the 3 a night | unattended-nights.md W1; nothing moves by itself to get the run back unless pre-authorised |
| The start time **passed during the outage**, the target still in its window | as the row above, at once | |
| The target's window **passed** during the outage | skipped with its reason; the next target whose constraints hold is chosen; going to it is again W1 | persistent-run.md (c) |
| **Start pressed after a start time** | the target starts at once if its window is open (a warning: "{target}'s start time {time} has passed: it starts at once"); skipped if its end has passed too | |
| **The clock cannot be trusted** | no start time can be judged: the run waits and refuses moves (persistent-run.md decision 8; unattended-nights.md W3) | the Sun guard and start times need the time |
| **Start time and the Moon** | the Moon rule is a constraint: at the start time, a target too near the Moon waits until the rule holds or its end, then is skipped | |
| **Start time and the meridian** | the flip guard holds (nothing starts that would straddle the flip); a target that starts past its meridian is reached on the right side by its Go to and needs no flip; a target that starts within its flip window waits for the flip point first, then its Go to (the dry run shows it) | sequencer.md flip guard; ADR 0077 |
| **Two targets overlapping** | start times must not go down along the plan's order: a later target with an earlier time is a **blocking** error (*Sort by start time* fixes it); two targets with the same time: blocking | one target at a time |
| **A start time in daylight** | a warning: the target waits for the night's start (`start.when_sun_below_deg`) | |
| **The Sun guard** | every Go to of the run is the server's ([ADR 0070](../../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md)) with its guard; the check works out the Sun's distance at the target's computed start and makes a target that the guard would refuse a blocking error ("{target} is {distance} degrees from the Sun at {time}") | no override in a run, ever |

### Validation messages

*Blocking* refuses Start (no "start anyway"); *warnings* are read and logged (sequencer.md). Each is a key with parameters.

| Key | Kind | Words (English) |
|---|---|---|
| `plan.check.no_targets` | blocking | "The plan has no target." |
| `plan.check.start_before_previous` | blocking | as above |
| `plan.check.same_start` | blocking | "{target} and {other} both start at {time}." |
| `plan.check.near_sun` | blocking | "{target} is {distance} degrees from the Sun at {time}: the Go to would be refused." |
| `plan.check.never_up` | blocking | "{target} never rises above {alt} degrees in the night of {date}." |
| `plan.check.no_frames` | blocking | "{target} has no block switched on." |
| `plan.check.unresolved` | blocking | "{target}: the object {id} is no longer in the catalogue or your objects." |
| `plan.check.no_solver` | blocking | "{target} centres at its start, and no plate solver is ready for {focal} mm." |
| `plan.check.start_passed` | warning | "{target}'s start time {time} has passed: it starts at once." |
| `plan.check.late_start` | warning | "{target} may start up to {minutes} minutes late: {previous} finishes its frame first." |
| `plan.check.short_window` | warning | "{target} gets {minutes} minutes before {reason}: {frames} of {total} frames." |
| `plan.check.waits_for_rise` | warning | "{target} waits until {time} to rise above {alt} degrees." |
| `plan.check.daylight_start` | warning | "{target} starts at {time}, before the night's start at {dark}: it will wait." |
| `plan.check.moon_near` | warning | "The Moon is {sep} degrees from {target} at {time} (minimum {min}): it waits or is skipped." |
| `plan.check.idle_gap` | warning | "The mount waits {minutes} minutes before {target}." |
| `plan.check.autofocus_untried` | warning | "Autofocus every {n} frames has not been tried on a real focuser." |

### The dry run output

`GET /api/plans/{id}/check` works out a **model night** with the plan's night, the box's site and its optics; no device is touched. The Dry run tab shows it in words, one line a step, and the Plan list takes its start and end columns from it:

```
Night of 2026-12-21. Dark from 18:42 to 06:05 (Sun below -12).
21:10  Cool the camera to -10 (from Start).
21:10  1 M42: Go to and centre. Ha 24 x 300 s, OIII 24 x 300 s in turn.
22:40  1 M42 ends: NGC 2024 starts. 18 of 48 frames done.            (warning: short window)
22:40  2 NGC 2024: Go to and centre. L 20 x 120 s.
23:20  2 NGC 2024: all frames done. The mount waits 10 minutes.
23:30  3 Horsehead: Go to and centre. Ha 30 x 300 s.
01:52  Meridian flip of the Horsehead.
05:10  3 Horsehead ends at dawn: 28 of 30 frames.
05:10  End: cooler off, park.
Totals: 4 h 52 min of exposure; 2 targets short of their frames.
If the power is cut at 02:00: ...  (the section of unattended-nights.md, for the chosen choice)
```

Each line carries its reason as a key and parameters (`timeline[] {t_utc, t_local, target_id, node_id, kind, key, params}`), so a translation keeps the order of its own language. The estimate assumes no cloud, Go to and centre in 3 minutes, autofocus in 4 minutes and a flip in 5 (the numbers are constants in `plannight.rs`, said in the dry run's foot, and to be replaced by measured ones).

## (f) *Use as target*

* **What it does.** On an object's card (Plan's target card, the Target tab after ADR 0084, and the Sky sheet's card on the deep-sky screen until slice S4), *Use as target* makes the object the target of **the Target form's selected target** in the active plan: its blocks, times and settings are kept, its object, name and framing angle (reset to the camera's) change. With an empty plan it adds the object as target 1. *Add to plan* appends a new target with the plan's defaults. Both are one request (`POST /api/plans/{id}/targets`) and both offer *Undo* in the acknowledgement line (10 s).
* **Looking never changes anything.** Opening a card, a search, a tap on the map, the Tonight list and the recent objects change no target. `lastObjectOf()` and `lastObject()` are removed from `store.ts`; the sky card's recents stay, as recents only.
* **The flip target** is the running target's own `object.id` (each target node carries it), never the last object looked at. *Centre on* centres on the selected target of the Target form. The *flip_no_target* reason becomes "This target has no object" (it cannot happen once every target has an id).
* **During a run**, *Use as target* on a target that has not started changes it (an edit of the run, with Undo); on the running target it is greyed with its reason (the running step is never changed).
* **The Sky sheet's card** on the solar screens keeps *Add to list* and Go to and gets neither action (the solar screens have no plan). On the deep-sky screen it gets both until slice S4 of [map-component.md](map-component.md) takes the sheet off deep sky (ADR 0084): then *Find a target* and *Add from search* focus the map's search in Plan and the Target tab has the actions.
* **Migration from "the last object looked at".** The device setting `capture-plan` becomes the box's plan. The first time the new Target form opens and the box has no plan, the page creates one, *Plan 1*, from that device setting (blocks from the filter, frames and extra steps; rounds; the end, flip, dither and cooler choices), **with no target**: the form then says "Choose a target: *Use as target* on an object's card." The target is never taken from the recent objects, so the old implicit behaviour does not come back through the migration. The device setting is left as it is (another device may still read it until it updates) and is no longer written.

## (g) The build plan

Small pull requests, one at a time on `web/src/deepsky`, `web/src/sky` and `web/src/shell` (one web agent at a time), server before UI. Each meets the definition of done of [persistent-run-testing.md](persistent-run-testing.md#definition-of-done-for-the-sequencers-pull-requests) where it applies, updates its [panels.md](panels.md) rows, `docs/reference/api.md`, `api-routes.json` and the OpenAPI file for a route, `docs/guide/` for what a person sees, the glossary or tour anchor for a new control. No pull request touches `crates/server/src/engine*` ([ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md)).

| PR | What | Files | Tests |
|---|---|---|---|
| **PL1** (server, pure; **is** the sequencer's S1 or comes right after it) | the plan form and the document types, the JSON Schema, `plancompile` (form to tree, stable ids), structural validation (no sky) | new `crates/server/src/plandoc.rs`, `plancompile.rs`; `crates/server/data/messages.en.json` (`plan.check.*`) | unit; **property tests**: compiling is deterministic; an edit that does not remove a block keeps every node id; a load and a save keep unknown fields at every level; a newer `schema_version` is refused unchanged; every enabled block becomes exactly one `expose` with its count; a generated tree validates against the schema. S1's rows |
| **PL2** (server) | the plan store and its routes: CRUD, `active`, `targets` (use as target, add), from a list, export, import | new `planstore.rs`, `planapi.rs`; `api.rs` (router); `api-routes.json`; `docs/reference/openapi.json`; `docs/reference/api.md` | as `skystore.rs`'s: a damaged file moved aside and the rest loaded; `.bak` used; `If-Match` `428`, `409`; limits `413`, `429`; `clean_text` on every name and note; the override fields dropped (R3); an id that is not a UUID is a `404` with no file opened; `no_route_that_moves_takes_a_list` still passes; the routes' tags |
| **PL3** (server) | the night: local times to UTC, start and end rules, the sky checks (altitude, Moon, Sun, meridian), the model night; `GET /api/plans/{id}/check` | new `plannight.rs`; `planapi.rs`; `skytonight.rs` (shares its night) | **property tests** over generated plans and nights: computed starts never go down along the order; no target starts while the Sun is above the plan's limit; a target never starts below its minimum; every skipped target has a reason; a plan's check is a pure function of (plan, night, site, optics, pack version). Unit tests for a clock change night and 01:30 belonging to the evening before |

**U2 status (2026-12-21):** built: `ds.plan_targets`, `ds.target_card`, the plan picker in Plan's toolbar, the numbered targets and the path on the map (Plan view). Not built (gaps, see panels.md): dragging a row, the night's date control, the *Dry run* chip, *Imaging* on the running row, a toolbar Search (removed by ADR 0084: the search is on the map).

**PL3 status (2026-12-20):** built: `plannight.rs` (the model night, pure), the sky checks and `GET /api/plans/{id}/check` with the real timeline (`sky_checked: true`, structural only while a recording runs, per question 6's default), the running-plan lock in `planstore.rs` (`409 error.plan.running`, `running_run_id`; nothing sets it until the run starts). **S6, PR 1 (2026-12-21, built):** `POST /api/run` (Start, tag `moves`), the executor `planrun.rs` (start-time and dark waits that move nothing, the Go to and centre, rotator, autofocus at the start, the frames), the running-plan lock set at Start and cleared at the end. **Not built:** `POST /api/run/{id}/edit` and `/undo`, `replace_by_run`'s caller, the carry-on after a power cut, the start choice (*Wait for me* / *Go back to the plan*). The estimates (3, 4, 5 minutes) are guesses until measured on a Pi; the Sun guard's 15 degrees in `plannight.rs` is a copy of the engine's private constant. The dry run's rules for what it models: a target also ends below its minimum altitude when it has no end altitude of its own; a frame costs its exposure only.

**U4 status (2026-12-21):** built: the Dry run tab (`ds.dry_run`, `deepsky/plan/DryRun.tsx`) and the Dry run chip in Plan's toolbar with its pop-over. Not built (gaps, see panels.md): the night's date control, a verdict that greys Start with the message (Start runs today's night runner, not the plan, until U5), the policy table and the power-cut section.

| **U1** (web) | **the explicit target**: the plan client (`web/src/deepsky/plan/api.ts`, a store per workspace), *Use as target* and *Add to plan* on the card, `lastObjectOf()` removed (Target form, *Centre on*, flip), the migration, single *Solve* and *Sync to this solve* in the Target form | `web/src/deepsky/plan/*` (new), `deepsky/capture/{store.ts,TargetForm.tsx,Centre.tsx}`, `web/src/sky/skyCard.tsx`, the page's catalog | Playwright on the simulators (phone and desktop viewports): looking at another object after *Use as target* changes nothing; *Use as target* then *Undo*; the migration makes *Plan 1* with no target; Solve shows a line, Sync asks |
| **U2** (web) | **the Plan workspace**: `ds.plan_targets` (new panel), the toolbar's plan picker and night, the map's numbered targets and path (`SkyMapView`'s `list` prop), `ds.target_card` from `ObjectCard` with the altitude curve | `web/src/deepsky/panels.tsx`, `deepsky/plan/*`, `web/src/sky/{SkyMapView.tsx,views.ts}`, `deepsky/framing.tsx` | the plan's targets numbered on the map in order; reorder by the menu twin; the card's actions; a phone sees a read-only list; tablet landscape and portrait layouts keep the map's minimum (sizes.md) |
| **U3** (web) | **the Target form's changes**: the target chooser, blocks with gain, start and end rules, centre at the start, autofocus every N with its note, Plan settings | `deepsky/capture/TargetForm.tsx`, `deepsky/plan/*` | each control greyed with its reason (no focuser, no gain, running target); start time entry without a native picker; the form edits the box's plan (a second browser context sees the change) |
| **U4** (web) | **the Dry run tab** (`ds.dry_run`) from `/check`, the Plan list's times, the Dry run chip | `deepsky/panels.tsx`, `deepsky/plan/DryRun.tsx` (new) | a plan with a short window shows its warning; a blocking error greys Start with the message |
| **S2 to S8** (server, the sequencer) | the run journal, the executor, the prologue, moves, triggers, the night's limits, the editor: as [persistent-run-testing.md](persistent-run-testing.md#definition-of-done-for-the-sequencers-pull-requests). The Plan adds: `wait_until` for start rules (S3), `slew_center` at a target's start (S5), the flip to each target's own id (S6), start times re-evaluated at recovery (S7), `POST /api/run/{id}/edit` writing the plan file too (S8) | the sequencer's files | the crash points of S2 to S8, plus: a power cut during a start-time wait carries on; the start time after a restart waits for Resume with *Wait for me* (no Go to sent: the scenario ledger) and runs the chain with *Go back to the plan*; `scripts/sim/power-cut-night.sh` with a plan of three targets of which one has a start time |
| **U5** (web) | Start from a plan (`POST /api/run`), Run state's "Waiting for {target}'s start", the edits of a running plan with Undo | `deepsky/capture/RunState.tsx`, `deepsky/plan/*` | an edit during a run applies at once and *Undo* puts it back; the running row is greyed; the waiting line counts down on the box's clock |

**U5 status (2026-12-21):** built: *Start the plan* in Run state (asks first, `POST /api/run {plan_id}`, greyed with its reason), the run drawn from `status.plan_run` (headline, target n of m, frames, a wait's end time and minutes left on the box's clock), Abort as Stop, the Plan toolbar's run chip, the status-bar message, the plan's lock kept in step with the run. **Not built (needs the box, S6 part 2):** the Start choice (not sent), Resume, the edits of a running plan with *Undo* (`/api/run/{id}/edit`), the running row's *Imaging* mark, and a countdown for a wait after a restart. Q9's hand run stays beside it.

**U7 status (2026-12-21):** built: edits and *Undo* of a live run (`api.ts` `editLive`, `undoRunEdit`; every change is one `set` of `targets`), the locks of the target in hand, the visited ones and any the box refuses, the *Imaging* mark, the stale-revision reload; Start without a mount (owner, 2026-12-21). **Gaps for the owner:** (1) the status does not say which targets have frames or whether an edit exists to undo, so a target with frames is locked only after the box refuses it, and *Undo* is shown only for an edit made on this page (lost on a reload); (2) a target in hand is read as `status.plan_run.target_id`, else `target_index`; (3) the plan's settings (end, cooler, flip) stay read only during a run (the box edits only targets).

Before the executor exists (S3), Q9 decides whether Sequence's Start runs the selected target through today's night runner.

**Definition of done for the Plan as a whole**: a plan of three targets, one with a start time, made in Plan, edited in Sequence, run on the simulators to its end with park; edited while it runs; the box killed during the start-time wait and during the second target (persistent-run-testing.md S1 to S8 rows pass for the steps involved); the plan file and the run's folder read back after each restart; `panels.md`, `docs/guide/`, `api.md` updated; tested on simulators only, said so.

### Hardware-checklist rows (for `docs/project/hardware-checklist.md`)

* **Centre at the start on real stars** at each focal length in use (needs #225): the time from the Go to to centred, and the rounds.
* **A start-time Go to at night with the owner present**: the plan's second target at a set time; note the time it started against the time set, and the Go to's landing.
* **A wait across the flip limit**: on the AM3 (stops tracking about 19 minutes past the meridian) and the HAE69C, a wait between targets that crosses the flip limit: tracking is switched off by the box at the limit, and the next Go to lands on the right side.
* **The box's local time on the Pi** with and without a time server and with the clock battery: the start times shown and the times the run used (persistent-run.md's clock rows).
* **The plan's check during a recording on a Pi 5** (Q6): the time one check takes, and the recording's dropped frames with checks running, against none.

## (h) Questions for the owner

**Answered 2026-12-20: the owner accepted all ten defaults.** Each question keeps its recommendation, its trade-off and its default; the line **Answer** says what was decided. The defaults are now the design.

1. **ADR 0070 R5 and a run from a plan.** R5 says no route takes a plan and moves the mount, and that "Run the list" needs "its own record, a dead-man lease, and no Sun override at all". A run of a plan moves the mount (centre at the start, start times, the flip, park). *Recommended*: amend R5 in the sequencer's ADR: a run is its own record (the frozen document and the journal of ADR 0080), started only by `POST /api/run` (tag `moves`, asks, lists the moves), never with a Sun override; the dead-man lease is replaced by the unattended rules (pre-authorisation, hard limits, *Wait*), because a run must not depend on a page (ADR 0057). Trade-off: R5's lease would stop a run when the page goes, which a night cannot have. Alternative: keep R5 and make every target's Go to a person's press, which ends start times for unattended nights. *Default until answered*: PL1 to U4 build nothing that moves; `POST /api/run` waits for the answer. (Today's `POST /api/night/plan` already sends a Go to by `object_id` for the flip while tagged `session`; the same amendment would tag it honestly.)
   **Answer:** Accepted default, 2026-12-20: R5 is amended by [ADR 0082](../../adr/0082-a-run-from-a-plan-moves-the-mount-on-its-own-record.md). A run from a plan is its own record and the unattended rules replace the dead-man lease; `POST /api/run` may be built. A list still never moves the mount.
2. **Edits to a running plan also change the stored plan?** *Recommended: yes*: the run is the plan's only writer while it runs, and each edit goes to both, so tomorrow's plan has tonight's changes. Trade-off: an experiment tonight changes tomorrow's plan; *Duplicate* before Start avoids it. Alternative: the run's copy only, with *Save to the plan* after the run. *Default*: yes.
   **Answer:** Accepted default, 2026-12-20: yes, the run is the plan's only writer while it runs and each edit goes to both.
3. **A long wait between targets: stay or park?** *Recommended*: stay on the previous target, tracking, with tracking off at the flip limit; no park by default. A *Park during waits longer than {minutes}* switch (off, 60 minutes) may come later. Trade-off: parking adds two long slews and needs a park position (ADR 0074); staying keeps a mount that may stop at its limit with nothing else wrong. *Default*: stay.
   **Answer:** Accepted default, 2026-12-20: stay on the previous target; no park by default.
4. **When to cool the camera before the first start time.** *Recommended*: at Start, so the camera is ready, and a dark library matches. Trade-off: on a battery, an early Start with a late first target spends power. Alternative: start cooling 15 minutes before the first target's start. *Default*: at Start.
   **Answer:** Accepted default, 2026-12-20: cool at Start.
5. **A plan run again another night: start fresh or take what is left?** *Recommended*: fresh, with the last run's counts shown read only. "Take what is left" across nights is the Projects work (later). Trade-off: a person who wants 10 hours on one target over three nights adjusts counts by hand until Projects exists. *Default*: fresh.
   **Answer:** Accepted default, 2026-12-20: fresh, the last run's counts shown read only.
6. **The plan's own checks during a recording** (ADR 0072 item 6: the sky answers from its cache only while a recording runs). A deep-sky night is one long recording, so editing a start time during a run would get no altitude check. *Recommended*: the plan's check is not a catalogue search (a few targets, a few hundred positions): let it run during a recording in the sky's pool at the lowest priority, one at a time, **after measuring it on a Pi 5** (the hardware row above); this is sky-map.md Q9 narrowed to the plan. Trade-off: a little CPU during a recording against edits checked blind. *Default until measured*: during a recording, structural checks only, and the time checks show "Worked out again when the recording ends".
   **Answer:** Accepted default, 2026-12-20: during a recording, structural checks only until measured on a Pi 5; the time checks say "Worked out again when the recording ends".
7. **Start-time semantics.** *Recommended*: "not before", and it ends the target before it after the frame in progress (ASIAIR-like, nothing thrown away). Trade-off: a 10 minute frame can make the start 10 minutes late. Alternative: a *hard start* per target that aborts the frame in progress (`abort_frame`). *Default*: finish the frame.
   **Answer:** Accepted default, 2026-12-20: not before, and the running frame is finished.
8. **The Moon and the planets as plan targets.** *Recommended*: not in the first release: their positions move in the night, *Centre on* refuses bodies (`recentre.rs`), and they are imaged from the planetary screen. Trade-off: no Moon mosaic in a deep-sky plan. *Default*: refused with the reason.
   **Answer:** Accepted default, 2026-12-20: refused with the reason in the first release.
9. **Before the sequencer's executor exists**: should Sequence's Start run the selected target through today's night runner (one target, no start time, which "survives nothing"), so U1 to U4 are usable on the simulators earlier? *Recommended: yes*, with *Start times need the new run (coming soon)* greyed in the form. Trade-off: a second path to remove later. Alternative: Start stays as today until S3. *Default*: yes.
   **Answer:** Accepted default, 2026-12-20: yes, Sequence's Start runs the selected target through today's night runner, with start times greyed ("coming soon").
10. **A new panel `ds.plan_targets`** (the plan's target list) in Plan, beside `ds.target_planner` (what is worth observing tonight). *Recommended: yes*: two jobs, two panels, and the five-panel cap on a tablet holds with the planner as a strip. Alternative: one panel with two tabs. *Default*: a new panel.
   **Answer:** Accepted default, 2026-12-20: a new panel `ds.plan_targets`.

## Panels to update when this is built

Not changed in this pull request (other work may touch [panels.md](panels.md)); the pull request that builds each piece changes its row:

| Panel | What changes |
|---|---|
| `ds.plan_targets` (new) | Plan, right, open; phone: More, read only; frame: none yet; release 0.1; backend: the plan store (PL2) and the check (PL3) |
| `ds.target_card` | built from `ObjectCard`: altitude curve, Moon, rise, transit and set, framing angle, note, *Use as target*, *Add to plan*; backend: plan store |
| `ds.framing` | "Missing: the plan's targets as a list with a path" and Sequence's "no plan store, no list" are built by U2 |
| `ds.target_form` | the target chooser, blocks with gain, start and end rules, centre at the start, autofocus every N, Plan settings; the last object looked at is gone; Solve and Sync |
| `ds.target_planner` | unchanged in job (ranking for tonight); its *Add to plan* uses the same route |
| `ds.tonight` | "placed targets" come from the plan's check |
| `ds.dry_run` | built from `GET /api/plans/{id}/check` (U4), before the sequencer's fault script |
| `ds.run_state` | Start from a plan; "Waiting for {target}'s start" |
| `ds.sequence_tree` | its document is the plan's generated tree (read only until the tree editor) |
| `ds.saved_targets` | *Make a plan from this list* |
| `ds.last_solve` | the Target form's single Solve and Sync move here when it is built |
| Settings: Sequencer defaults | the plan's default blocks, constraints and centre at the start |

## What could not be verified

* Nothing here was run. Every statement about the code is from reading `main` at `ff47d6a2`.
* The `WS-Plan` frame on the canvas was not opened (it is private); the layout above follows sky-map.md's Plan dock and adds the list panel.
* The time a plan's check takes on a Pi 5, during a recording or not (Q6), is not measured.
* Whether `GET /api/sky/visibility`'s 25-point curve is fine enough for the card's band and start mark was not checked against a drawing.
* api.md still says "`user:` ids do not exist yet" for `POST /api/mount/goto`, while `gotoapi.rs`'s tests send a `user:` id; this design relies on `user:` targets working for Go to and *Centre on*, which should be confirmed before PL2.
* The estimates of the dry run (3 minutes to centre, 4 to autofocus, 5 to flip) are guesses until measured.

## Owner's decisions of 2026-12-21

* The Inspector's **If it fails** becomes a per-step policy field of the plan (see [error-handling.md](error-handling.md) and [sequencer.md](sequencer.md)); it stays *Coming soon* until lane L2 adds the field to the plan document.
* The plan is autosaved on the box: *Save* stays greyed with "saved on the box, revision N"; a named snapshot comes later only if asked.
