# 0082. A run from a plan moves the mount on its own record

- Status: Accepted (built, simulators only: `/api/run`, resume, `runresume.rs`, `planrun.rs`; the owner decided on 2026-12-20, question 1 of the Plan design)
- Date: 2026-12-20
- Amends: [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) rule R5 (the second sentence only; the rest of R5 and R1 to R4, R6, R7 stand)
- Related: [0057](0057-the-box-never-depends-on-a-connected-client.md), [0080](0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md), [0030](0030-confirm-our-own-stops-never-interfere.md)
- Design: [plan-workspace.md](../project/deep-sky/plan-workspace.md), [unattended-nights.md](../project/deep-sky/unattended-nights.md)

## Context

ADR 0070 R5 says: "No route takes a list id (or a plan, a tour, a queue) and moves the mount. [...] 'Run the list' is not built without its own record, a
dead-man lease, and no Sun override at all." It was written before the Plan existed, to keep an imported list from becoming a way to move the mount.

The Plan design (PL1 onwards) is a run of several targets with start times: Start centres on the first target, each start time brings a Go to, a flip
may follow, the run parks at the end. A night run must not depend on a page being open ([0057](0057-the-box-never-depends-on-a-connected-client.md)),
and a dead-man lease (a move that stops when nobody renews it) would stop the run the moment the owner's phone sleeps or walks out of range. The
owner decided (2026-12-20, question 1, accepted default) that R5's lease is replaced, for a run from a plan, by the run's own record and the
unattended rules.

## Decision

**What R5 said, and what changes.** R5's words "'Run the list' is not built without its own record, a dead-man lease, and no Sun override at all" now
read: a **run from a plan** is built with its own record (the frozen document and the journal of ADR 0080), started by an explicit user action, with the
unattended rules (ADR 0080 and `unattended-nights.md`) **in place of a dead-man lease**, and with no Sun override at all. Nothing else in R5 changes.

**What does not change.**

- **A list never moves the mount.** A list of targets in the sky list (an observation list, a tour, a queue) is references and notes only. No route
  takes a list id and moves the mount; setting a list's "next" moves nothing. The route-table test `no_route_that_moves_takes_a_list` stays as it is: a
  route tagged `moves` may name a **plan in its body** (`POST /api/run` takes `{plan_id, ...}`) but never a list or the sky store in its path, and no
  route under `/api/sky/` is tagged `moves`.
- **No move without a started run.** The mount moves for a run only after `POST /api/run`; a plan on disk, an edit of a plan, an import or a stored
  start time never moves anything. A plan is a document; a run is the act.
- **Start is tagged `moves` and asks first.** `POST /api/run` is `moves` in `api-routes.json`, needs `confirm: true`, and its confirmation lists the
  moves the run will make (centre at the start, start times, flips, park). An agent must ask before calling it.
- **The Sun guard covers every Go to of a run** (R2): the server's own Go to by id, judged again for each target and each recovery. A run takes **no
  Sun override**: no `allow_near_sun`, no ticket (R3, R4), never stored in a plan or a run. A target the guard refuses is skipped with its reason
  (`skip_target`), never forced. A plan that holds an override field has it dropped.
- **One press, one move stays true outside a run**: a Go to from the sky is `POST /api/mount/goto`, once per confirmation (R1 to R4, R6, R7).
- **Stop always works**: a person's Stop and Pause end a run's moves at once (ADR 0030 still applies to every stop of ours).

**What replaces the lease (the safeguards).**

1. **A run is a document with a journal** ([0080](0080-a-deep-sky-run-is-a-document-on-the-box-and-carries-on-after-a-power-cut.md)): the frozen plan,
   every step, every move and every decision are written before they happen; a person can read what the box did and why, and after a power cut it
   knows what was its own.
2. **A started run is an explicit user action**: the Start sheet, with the confirmation above, the unattended choice made there
   (*Wait for me* by default, *Go back to the plan* only when picked) and the run's frozen targets.
3. **The unattended rules** (`unattended-nights.md`): with nothing pre-authorised the run never moves the mount, the rotator or a cover's arm to
   recover; every wait has a deadline and a fallback that never moves; a pre-authorised recovery moves only to the run's own targets from the frozen
   document, after the pointing is proven by a solve, with a trusted clock, a few times a night at most.
4. **The hard limits, checked before each automatic move**: at least 30 degrees from the Sun for an automatic move (never below the server's guard),
   altitude at least 20 degrees, the optical setup's forbidden positions and the mount's limits, no `allow_unsynced_clock`, no coordinate typed
   during the night. The fixed ones cannot be loosened by the person.
5. **The mount-fault rule** stands: a mount that did not do what it was told gets only stops until a person has looked, even when pre-authorised.
6. **Stop always works** (above), from any page, the status bar or the API, and needs no lease to be renewed.

## Alternatives considered

- **Keep R5's dead-man lease for a run.** Rejected: the lease would end a run when the page goes away, which a night in a field cannot have, and it
  would make the run depend on a client, against ADR 0057. The safety the lease gave (nothing moves without someone watching) is replaced by the
  start action, the limits and the fallbacks that do not move.
- **Keep R5 as written and make every target's Go to a person's press.** Rejected: it ends start times and unattended nights, which the owner wants
  in the first release (walk-through decision 6).
- **Only a note in ADR 0070.** Rejected: this is a cross-cutting decision about who may move the mount; it gets its own record, and 0070 points here.

## Consequences

- Easier: a plan with start times runs through the night with the page closed; the rule that decides it is one place, and it is the unattended
  rules already designed and tested.
- Harder: `POST /api/run` is the one route that moves the mount for a stretch of hours on one confirmation, so its confirmation must list the moves,
  and the hard limits must be tested as a property, not trusted.
- Tests this record adds to the promised ones, written with the code:
  `no_route_that_moves_takes_a_list` is kept unchanged and gains a case that `POST /api/run` is allowed because it names a plan in its body only;
  `a_run_never_carries_a_sun_override` (a plan or run with `allow_near_sun` or a ticket has it dropped and counted; a near-Sun target is skipped, not
  forced); `a_plan_on_disk_never_moves_the_mount` (an edit, an import and a stored start time send no mount command); `start_without_confirm_is_refused`
  and `start_is_tagged_moves`; the property test of `unattended-nights.md` (every automatic Go to is by id, to a frozen target, after a proven
  pointing, inside the limits, at most the allowed number of times); `stop_ends_a_run_with_no_page_connected`.
- Today's `POST /api/night/plan` already sends a Go to by `object_id` for the flip while tagged `session`: the same code is tagged `moves` when the
  run replaces it.
- To watch: that "a run from a plan" stays the only exception: a new way to move from a list or a tour is still R5's refusal until it has its own
  record.
