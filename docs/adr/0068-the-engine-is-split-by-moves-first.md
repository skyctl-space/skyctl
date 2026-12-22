# 0068. The engine is split by moves first, then by seams

- Status: Proposed (the tools are in the same pull request as this record; the split itself starts when its safety net is on main)
- Date: 2026-12-15
- Related: [0004](0004-engine-actor-and-transport.md) (one engine thread), [0030](0030-confirm-our-own-stops-never-interfere.md) (our own stops), [0052](0052-no-device-call-may-block-the-engine-without-a-deadline.md) (no blocking device call), [0054](0054-an-event-journal-with-a-position-so-a-client-that-was-away-can-catch-up.md) (the journal is a contract)

## Context

`crates/server/src/engine.rs` is one file of about 11,300 lines, with 256 fields in one struct, a `handle()` of about 130 arms and a quarter of
its lines in test modules. It is where every device, every capture job and the tracker meet, so every feature pull request touches it and
every second branch conflicts with the first. The deep-sky work needs room in it: a second camera, a guide loop of its own, a sequencer, a
mount that can be driven from more than one place. Making that room by rewriting the engine is the risky way: the engine is what keeps the
Sun in the frame and what stops the mount, and no test of ours can show that a rewritten loop behaves as the old one did on a real mount.

## Decision

1. **Move first, change later.** The first part of the split (the "move window") changes no line of code. Functions, types and tests are
   moved out of `engine.rs` into files of `crates/server/src/engine/`, into a second `impl Engine { }` block each; the only edits allowed in
   a move are `use` and `mod` lines, a wider visibility (`fn` to `pub(super) fn`) and the `impl Engine {` wrapper with its closing brace.
   After the moves, `handle()` is turned into a router by moving the body of each arm into a function of its own (the arm bodies keep their
   lines). Only then do the seams come (groups of fields, one place for mount calls, a camera port), each behaviour-preserving, each with the
   goldens unchanged.
2. **A move is checked by a tool, not by a reader.** `scripts/check-move.sh <base>` compares the lines of `engine.rs` and `engine/**` at the
   base with the working tree (whitespace-normalised, comments included) and fails, naming the lines, when anything but the allowed edits
   differs. It also fails on a `std::fs::write` or `thread::sleep` that appears more often than before. A reviewer reads its output and CI,
   not the diff. For the pull requests that turn arms into functions it has a `--body` mode that ignores function headers and arm heads and
   still compares every line of the bodies.
3. **A move is generated, never merged by hand.** `scripts/refactor/move.py <target file> <functions...>` cuts the named functions with their
   doc comments and attributes and writes them into the target file; it refuses a dirty tree and does nothing when run twice. When main moves
   under a move pull request, the branch is thrown away and the script is run again on the new main.
4. **One refactor pull request at a time, and a quiet window.** During the move window (about two weeks) no feature pull request touches
   `crates/server/src/engine*`; a bug fix for the solar product goes first and the refactor is regenerated. A branch that was open across a
   move rebases, takes main's side for `engine.rs` and re-applies its hunk in the file `scripts/refactor/where.py <function>` names.
5. **The net comes before the first move.** Before any move, scenarios on the simulators record what the engine did (the journal's decisions,
   the mount's commands, the camera's, the files written, the shape of the status) as golden files; a move or a seam that changes one is wrong
   until proven otherwise, and a golden is re-recorded only by a pull request that means to change behaviour, with the reason stated.
6. **The rule for the sequencer that comes later:** a sequencer only returns commands (the engine alone moves the hardware); the deep-sky
   sequencer, which must survive a restart, sets the rest of its contract when it is built. Nothing of it is built in this stage.

The plan, the order of the pull requests and the risks are in `docs/project/` (the stage 1 refactor plan, revision 2).

## Alternatives considered

- **Rewrite the engine around actors in one step** — one large change that no test of ours can prove equal to the old behaviour; a revert would
  undo months. Rejected: the actors come later, plugged into seams that the moves and the groups prepare.
- **Split by hand, reviewed by reading the diff** — a 1,000-line move reads as 2,000 changed lines and hides the one edited line among them.
  A tool that proves "same lines" turns the review into reading its output.
- **Let feature work continue in `engine.rs` during the split** — every move would conflict with every open branch, and the conflicts would be
  resolved by hand in the file that matters most. A short quiet window costs less than that.
- **Leave the file as it is and add the second camera beside it** — the new devices would be written into the same 256 fields and the same
  loop; every later change would be harder than this one.

## Consequences

- Every later diff in the engine is small and local, and agents stop colliding in one file.
- A pure move can be reviewed in minutes and reverted with one `git revert`.
- For about two weeks a feature that needs `engine.rs` waits, or is re-applied by hand with `where.py`.
- `check-move.sh` ignores `use` lines and visibility, so it cannot prove that a changed `use` does not shadow a name; the compiler, the goldens and
  the unit tests are the other half of the proof.
- A move changes no behaviour by construction; the seams that follow do not, and they rest on the goldens and on the Sun session that
  the owner runs on the Pi after each minor release.

## Addendum, 2026-12-17: the camera thread is on by default

The camera port (a seam of this record) has its second implementation, one thread per opened camera (PRs 26, 27a and 27b,
[camera-thread-field-test.md](../project/camera-thread-field-test.md)). The owner decided to have it on by default now, to test it in use and fix
forward. This replaces the plan's condition R4 (on by default only after a Sun session with bursts and lanes and the switch on), which was not met.

- The camera is read on a thread of its own unless `SKYCTL_CAMERA_THREAD` is `0`, `false`, `off` or `no`. The engine stays the only one that
  drives it, so [0004](0004-engine-actor-and-transport.md) holds for the mount and for every decision.
- The path without the thread stays: CI runs the server's tests with the default and again with `SKYCTL_CAMERA_THREAD=0`.
- The running path is written in the app's log (`camera path: ...`, at start and at each camera open), in every line of the session log
  (`camera_thread`) and in the summary of the diagnostics file.
- The field test ran on an Apollo-M Mini. On 2026-12-17 the ZWO ASI533MC Pro, a cooled camera, passed with the thread on: cooling, bursts, a two-lane recording with 0 dropped frames, cooler changes during a 10 s exposure, STOP, 5 reopens, and the cooler switched off and the power off at the end of a recording. Not field tested: QHY cameras.
- Rollback: `Environment=SKYCTL_CAMERA_THREAD=0` and a restart; nothing is stored because of the thread.

## Addendum, 2026-12-22: the move window is closed

The move window of decision 4 closed on 2026-12-16 (recorded in the plan sync of that day); the owner confirmed it on 2026-12-22. Feature and fix pull requests may edit `crates/server/src/engine*` under the normal review rules and need no exception. What stays: a refactor or move pull request is generated, proven by `scripts/check-move.sh`, never edits a line it moves, never re-records a golden, and is the only refactor open at a time.
